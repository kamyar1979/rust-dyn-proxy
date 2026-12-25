use proc_macro::TokenStream;
use quote::{quote, ToTokens};
use syn::{Attribute, Block, Ident, ImplItem, ImplItemFn, ItemTrait, Lifetime, Meta, parse_macro_input, Pat, Stmt, TraitItem, Type};
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use core::default::Default;
use std::ops::Deref;
use syn::token::Brace;
use syn::visit::{self, Visit};
use syn::Visibility::Inherited;
use syn::FnArg::{Receiver, Typed};

extern crate proc_macro;

fn debug_log(message: impl AsRef<str>) {
    #[cfg(debug_assertions)]
    {
        if std::env::var_os("DYNAMIC_PROXY_DEBUG").is_some() {
            eprintln!("[dynamic_proxy] {}", message.as_ref());
        }
    }

    #[cfg(not(debug_assertions))]
    {
        let _ = message;
    }
}

/// Parses the macro argument: exactly one interceptor type, which may be generic.
fn parse_interceptor(input: ParseStream) -> syn::Result<Type> {
    const USAGE: &str = "dynamic_proxy expects exactly one interceptor type, e.g. `#[dynamic_proxy(MyInterceptor)]`";

    if input.is_empty() {
        return Err(input.error(USAGE));
    }
    let interceptor = input.parse()?;
    input.parse::<Option<syn::Token![,]>>()?;
    if !input.is_empty() {
        return Err(input.error(USAGE));
    }
    Ok(interceptor)
}

/// Finds borrows which cannot be `'static`, at any depth of a type.
///
/// Named lifetimes nested in other types are left to the compiler, because they may be
/// bounded by `'static`.
#[derive(Default)]
struct BorrowFinder {
    found: bool,
}

impl<'ast> Visit<'ast> for BorrowFinder {
    fn visit_type_reference(&mut self, reference: &'ast syn::TypeReference) {
        self.found |= reference.lifetime.is_none();
        visit::visit_type_reference(self, reference);
    }

    fn visit_lifetime(&mut self, lifetime: &'ast Lifetime) {
        self.found |= lifetime.ident == "_";
    }

    // Elided lifetimes in `fn(&T)` and `Fn(&T)` are higher-ranked, so these types own their data.
    fn visit_type_bare_fn(&mut self, _: &'ast syn::TypeBareFn) {}
    fn visit_parenthesized_generic_arguments(&mut self, _: &'ast syn::ParenthesizedGenericArguments) {}
    // `<&T as Trait>::Output` can be an owned type.
    fn visit_qself(&mut self, _: &'ast syn::QSelf) {}
}

fn is_borrowed(ty: &Type) -> bool {
    if let Type::Reference(reference) = ty {
        if reference.lifetime.as_ref().is_some_and(|lifetime| lifetime.ident != "static") {
            return true;
        }
    }
    let mut finder = BorrowFinder::default();
    finder.visit_type(ty);
    finder.found
}

fn is_unit(ty: &Type) -> bool {
    match ty {
        Type::Tuple(tuple) => tuple.elems.is_empty(),
        Type::Paren(paren) => is_unit(&paren.elem),
        Type::Group(group) => is_unit(&group.elem),
        _ => false,
    }
}

/// Returns the attribute to copy to the generated method, leaving out the ones which are only
/// allowed on the trait declaration.
fn impl_attribute(attr: &Attribute) -> Option<Attribute> {
    let trait_only = |meta: &Meta| meta.path().is_ident("deprecated") || meta.path().is_ident("must_use");

    if trait_only(&attr.meta) {
        return None;
    }
    if attr.path().is_ident("cfg_attr") {
        if let Ok(metas) = attr.parse_args_with(Punctuated::<Meta, syn::Token![,]>::parse_terminated) {
            // The first item is the condition, the rest are attributes.
            if metas.iter().skip(1).any(trait_only) {
                let kept: Vec<_> = metas.iter().enumerate()
                    .filter(|(index, meta)| *index == 0 || !trait_only(meta))
                    .map(|(_, meta)| meta)
                    .collect();
                return (kept.len() > 1).then(|| syn::parse_quote!(#[cfg_attr(#(#kept),*)]));
            }
        }
    }
    Some(attr.clone())
}

#[proc_macro_attribute]
// _metadata is argument provided to macro call and _input is code to which attribute like macro attaches
pub fn dynamic_proxy(_metadata: TokenStream, _input: TokenStream) -> TokenStream {
    let input_trait = parse_macro_input!(_input as ItemTrait);
    let imp = match parse_interceptor.parse(_metadata) {
        Ok(interceptor) => interceptor,
        Err(error) => {
            // Keep the trait, so that its usages do not report unrelated errors.
            let error = error.to_compile_error();
            return TokenStream::from(quote!(#input_trait #error));
        }
    };
    let inp = &input_trait;
    let name = &input_trait.ident;
    let (impl_generics, ty_generics, where_clause) = input_trait.generics.split_for_impl();
    let unsafety = &input_trait.unsafety;
    debug_log(format!("generating impl for trait `{name}`"));

    // let tr = input_trait.to_token_stream();
    let body = input_trait.items.iter().filter_map(|item| {
        match item {
            // Methods with a default body keep it.
            TraitItem::Fn(ti) if ti.default.is_some() => None,
            TraitItem::Fn(ti) => {
                let func = ti.to_owned();
                let signature = func.sig;
                let is_async = signature.asyncness.is_some();
                let func_name = signature.ident.unraw().to_string();
                debug_log(format!("processing method `{}`", func_name));
                let mut errors = Vec::new();
                // Hygienic name, it can not collide with the method arguments
                let proxy_receiver = Ident::new("proxy_receiver", proc_macro::Span::mixed_site().into());
                let receiver_stmt: Vec<Stmt> = match signature.inputs.first() {
                    Some(Receiver(receiver)) => {
                        let self_token = &receiver.self_token;
                        // Deref coercion covers `self`, `&self`, `&mut self`, `Box<Self>`, `Arc<Self>`...
                        syn::parse_quote!(let #proxy_receiver: &Self = &#self_token;)
                    }
                    _ => {
                        errors.push(syn::Error::new_spanned(
                            &signature.ident,
                            "dynamic_proxy only supports methods with a `self` receiver",
                        ).to_compile_error());
                        Vec::new()
                    }
                };
                let args: Vec<_> = signature.inputs.iter().filter_map(|a| {
                    match a {
                        Typed(t) => match t.clone().pat.deref() {
                            Pat::Ident(id) => {
                                if is_borrowed(&t.ty) {
                                    errors.push(syn::Error::new_spanned(
                                        &t.ty,
                                        "dynamic_proxy does not support borrowed arguments; use owned 'static + Send + Sync arguments",
                                    ).to_compile_error());
                                }
                                Some(id.clone().ident)
                            },
                            _ => {
                                errors.push(syn::Error::new_spanned(
                                    &t.pat,
                                    "dynamic_proxy only supports identifier arguments",
                                ).to_compile_error());
                                None
                            }
                        },
                        _ => None
                    }
                }).collect();
                let arg_names = args.iter().map(|i| i.unraw().to_string());
                let r = &signature.output;
                let (return_type, returns_unit) = match r {
                    syn::ReturnType::Type(_, t) => {
                        if is_borrowed(t) {
                            errors.push(syn::Error::new_spanned(
                                t,
                                "dynamic_proxy does not support borrowed return values; use owned 'static + Send + Sync return values",
                            ).to_compile_error());
                        }
                        (t.deref().to_token_stream(), is_unit(t))
                    },
                    _ => (quote!(()), true)
                };
                let invocation_stmt: Vec<Stmt> = syn::parse_quote!(
                                        let mut invocation_info = ::dynamic_proxy::InvocationInfo {
                        func_name: #func_name,
                        arg_names: &[#(#arg_names),*],
                        arg_values: &[#(::std::boxed::Box::new(#args)),*],
                        return_type: ::std::any::TypeId::of::<#return_type>(),
                        return_value: None
                    };
                );
                
                let call_stmt: Vec<Stmt> =
                    match (is_async, returns_unit)
                    {
                        (true, true) => syn::parse_quote!(
                    ::dynamic_proxy::AsyncDynamicProxy::call_async(#proxy_receiver, &mut invocation_info).await;
                        ),
                        (true, false) => syn::parse_quote!(
                    ::dynamic_proxy::AsyncDynamicProxy::call_async(#proxy_receiver, &mut invocation_info).await;
                    return invocation_info.try_take_return_value::<#return_type>().unwrap_or_else(|err| panic!("{}", err));
                        ),
                        (false, true) => syn::parse_quote!(
                    ::dynamic_proxy::DynamicProxy::call(#proxy_receiver, &mut invocation_info);
                        ),
                        (false, false) => syn::parse_quote!(
                    ::dynamic_proxy::DynamicProxy::call(#proxy_receiver, &mut invocation_info);
                    return invocation_info.try_take_return_value::<#return_type>().unwrap_or_else(|err| panic!("{}", err));
                        )
                    };
                
                let stmt = if errors.is_empty() {
                    [receiver_stmt, invocation_stmt, call_stmt].concat()
                } else {
                    // Only report our own errors, not the ones caused by an invalid body
                    syn::parse_quote!(#(#errors)* ::std::unreachable!())
                };
                
                Some(ImplItem::Fn(ImplItemFn {
                    attrs: func.attrs.iter().filter_map(impl_attribute).collect(),
                    vis: Inherited,
                    defaultness: None,
                    sig: signature,
                    block: Block {
                        brace_token: Brace::default(),
                        stmts: stmt,
                    },
                }))
            }
            TraitItem::Const(item) if item.default.is_none() => {
                Some(syn::parse_quote! {
                    compile_error!("dynamic_proxy does not support required associated constants");
                })
            }
            TraitItem::Type(item) if item.default.is_none() => {
                Some(syn::parse_quote! {
                    compile_error!("dynamic_proxy does not support required associated types");
                })
            }
            &_ => None
        }
    });

    TokenStream::from(quote! {
        #inp
        #unsafety impl #impl_generics #name #ty_generics for #imp #where_clause {
            #(#body)*
        }
    })
}
