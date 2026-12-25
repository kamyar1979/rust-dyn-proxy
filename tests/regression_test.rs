use dynamic_proxy::{dynamic_proxy, AsyncDynamicProxy, DynamicProxy, InvocationInfo};
use std::marker::PhantomData;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Records every call, and returns `42` when the method returns an `i32`.
#[derive(Default)]
pub struct Recorder {
    calls: Mutex<Vec<String>>,
}

impl Recorder {
    fn record(&self, invocation: &mut InvocationInfo) {
        self.calls.lock().unwrap().push(format!(
            "{}({})",
            invocation.func_name,
            invocation.arg_names.join(", ")
        ));
        if invocation.return_type == std::any::TypeId::of::<i32>() {
            invocation.set_return_value(42);
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl DynamicProxy for Recorder {
    fn call(&self, invocation: &mut InvocationInfo) {
        self.record(invocation);
    }
}

impl AsyncDynamicProxy for Recorder {
    async fn call_async(&self, invocation: &mut InvocationInfo<'_>) {
        self.record(invocation);
    }
}

#[dynamic_proxy(Recorder)]
trait Units {
    #[allow(clippy::unused_unit)]
    fn explicit_unit(&self) -> ();
    #[allow(clippy::unused_unit)]
    async fn explicit_unit_async(&self) -> ();
}

#[tokio::test]
async fn explicit_unit_needs_no_return_value() {
    let recorder = Recorder::default();
    recorder.explicit_unit();
    recorder.explicit_unit_async().await;
    assert_eq!(recorder.calls(), ["explicit_unit()", "explicit_unit_async()"]);
}

#[dynamic_proxy(Recorder)]
trait Defaults {
    fn required(&self) -> i32;
    fn with_default(&self) -> i32 {
        self.required() + 1
    }
    fn constructor() -> i32 {
        7
    }
}

#[test]
fn default_body_is_kept() {
    let recorder = Recorder::default();
    assert_eq!(recorder.with_default(), 43);
    assert_eq!(recorder.calls(), ["required()"]);
    assert_eq!(<Recorder as Defaults>::constructor(), 7);
}

#[dynamic_proxy(Recorder)]
trait RawIdentifiers {
    fn r#match(&self, r#type: i32);
}

#[test]
fn raw_identifiers_have_no_prefix() {
    let recorder = Recorder::default();
    recorder.r#match(1);
    assert_eq!(recorder.calls(), ["match(type)"]);
}

#[dynamic_proxy(Recorder)]
trait Receivers {
    fn by_box(self: Box<Self>) -> i32;
    fn by_rc(self: Rc<Self>) -> i32;
    fn by_arc(self: Arc<Self>) -> i32;
    fn by_pin(self: Pin<&Self>) -> i32;
    #[allow(clippy::needless_arbitrary_self_type)]
    fn by_typed_ref(self: &Self) -> i32;
    #[allow(clippy::needless_arbitrary_self_type)]
    fn by_typed_value(self: Self) -> i32;
    async fn by_arc_async(self: Arc<Self>) -> i32;
    // Same names as the variables of the generated body
    fn clashing_names(&self, proxy_receiver: i32, invocation_info: i32) -> i32;
}

#[tokio::test]
async fn all_receivers_reach_the_interceptor() {
    assert_eq!(Box::new(Recorder::default()).by_box(), 42);
    assert_eq!(Rc::new(Recorder::default()).by_rc(), 42);
    assert_eq!(Pin::new(&Recorder::default()).by_pin(), 42);
    assert_eq!(Recorder::default().by_typed_ref(), 42);
    assert_eq!(Recorder::default().by_typed_value(), 42);
    assert_eq!(Recorder::default().clashing_names(1, 2), 42);

    let shared = Arc::new(Recorder::default());
    assert_eq!(shared.clone().by_arc(), 42);
    let task = tokio::spawn(shared.clone().by_arc_async());
    assert_eq!(task.await.unwrap(), 42);
    assert_eq!(shared.calls(), ["by_arc()", "by_arc_async()"]);
}

#[dynamic_proxy(Recorder)]
trait Attributes {
    #[deprecated(note = "still callable")]
    fn old(&self) -> i32;
    #[must_use]
    fn important(&self) -> i32;
    #[cfg_attr(all(), deprecated, doc = "conditional")]
    fn old_conditional(&self) -> i32;
    #[cfg(any())]
    fn disabled(&self) -> MissingType;
}

#[test]
#[allow(deprecated)]
fn trait_only_attributes_are_accepted() {
    let recorder = Recorder::default();
    assert_eq!(recorder.old(), 42);
    assert_eq!(recorder.important(), 42);
    assert_eq!(recorder.old_conditional(), 42);
}

/// # Safety
/// Nothing to uphold, only used to check the generated `unsafe impl`.
#[dynamic_proxy(Recorder)]
unsafe trait UnsafeTrait {
    fn in_unsafe_trait(&self) -> i32;
}

#[test]
fn unsafe_trait_is_implemented() {
    assert_eq!(Recorder::default().in_unsafe_trait(), 42);
}

struct GenericRpc<A, B>(PhantomData<(A, B)>);

impl<A, B> DynamicProxy for GenericRpc<A, B> {
    fn call(&self, invocation: &mut InvocationInfo) {
        invocation.set_return_value(std::any::type_name::<(A, B)>());
    }
}

#[dynamic_proxy(GenericRpc<String, i32>,)]
trait GenericInterceptor {
    fn name(&self) -> &'static str;
}

#[test]
fn interceptor_can_be_generic() {
    assert_eq!(
        GenericRpc::<String, i32>(PhantomData).name(),
        std::any::type_name::<(String, i32)>()
    );
}

type Callback = Box<dyn Fn(&str) -> usize + Send + Sync>;

#[dynamic_proxy(Recorder)]
trait StaticPayloads {
    fn text(&self, value: &'static str, nested: Option<&'static [&'static str]>) -> i32;
    fn callbacks(
        &self,
        pointer: fn(&str) -> &str,
        closure: Box<dyn Fn(&str) -> usize + Send + Sync>,
        alias: Callback,
    ) -> i32;
}

#[test]
fn static_payloads_are_accepted() {
    let recorder = Recorder::default();
    assert_eq!(recorder.text("a", Some(&["b"])), 42);
    assert_eq!(
        recorder.callbacks(|s| s, Box::new(|s| s.len()), Box::new(|s| s.len())),
        42
    );
}
