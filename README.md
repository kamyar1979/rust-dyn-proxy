# Dynamic Proxy for Rust

`dynamic-proxy` lets you describe remote or dynamic operations as normal Rust
trait methods, then route every call through one interceptor.

It is built for RPC-like applications: database functions, JSON-RPC methods,
service calls, command dispatchers, or any system where the method name and
arguments need to be inspected at runtime and sent somewhere else.

```rust,ignore
#[dynamic_proxy(DbRpc)]
pub trait AccountFunctions {
    fn get_balance(&self, account_id: String) -> i64;
    fn transfer(&self, from: String, to: String, amount: i64);
}
```

The generated implementation keeps the trait as the typed public API. The
interceptor receives an `InvocationInfo` containing the function name, argument
names, boxed argument values, and expected return type.

## Install

```toml
[dependencies]
dynamic-proxy = "2.0.0"
```

## Basic Example

```rust
use std::any::TypeId;
use dynamic_proxy::{dynamic_proxy, DynamicProxy, InvocationInfo};

pub struct CalculatorRpc;

impl DynamicProxy for CalculatorRpc {
    fn call(&self, invocation: &mut InvocationInfo) {
        let a = invocation.get_arg_value::<i32>(0);
        let b = invocation.get_arg_value::<i32>(1);

        assert_eq!(invocation.arg_names, ["a", "b"]);
        assert_eq!(invocation.get_arg_type(0), TypeId::of::<i32>());
        assert_eq!(invocation.return_type, TypeId::of::<i32>());

        let result = match invocation.func_name {
            "add" => a + b,
            "subtract" => a - b,
            _ => panic!("unknown function: {}", invocation.func_name),
        };

        invocation.set_return_value(result);
    }
}

#[dynamic_proxy(CalculatorRpc)]
pub trait Calculator {
    fn add(&self, a: i32, b: i32) -> i32;
    fn subtract(&self, a: i32, b: i32) -> i32;
}

let rpc = CalculatorRpc;
assert_eq!(rpc.add(6, 7), 13);
assert_eq!(rpc.subtract(8, 3), 5);
```

## RPC-Style Example

The interceptor is where you translate the dynamic invocation into your actual
protocol. For example, an interceptor for database functions might convert
`InvocationInfo` into a SQL call:

```rust
use dynamic_proxy::{dynamic_proxy, DynamicProxy, InvocationInfo};

pub struct DbRpc;

impl DynamicProxy for DbRpc {
    fn call(&self, invocation: &mut InvocationInfo) {
        match invocation.func_name {
            "get_balance" => {
                let account_id = invocation.get_arg_value::<String>(0);

                // Your real implementation could call:
                // select get_balance(account_id := $1)
                let balance = call_database_function(account_id);

                invocation.set_return_value(balance);
            }
            "transfer" => {
                let from = invocation.get_arg_value::<String>(0);
                let to = invocation.get_arg_value::<String>(1);
                let amount = invocation.get_arg_value::<i64>(2);

                // Your real implementation could call:
                // select transfer(from := $1, to := $2, amount := $3)
                call_transfer_function(from, to, amount);
            }
            _ => panic!("unknown database function: {}", invocation.func_name),
        }
    }
}

#[dynamic_proxy(DbRpc)]
pub trait AccountFunctions {
    fn get_balance(&self, account_id: String) -> i64;
    fn transfer(&self, from: String, to: String, amount: i64);
}

fn call_database_function(_account_id: &String) -> i64 {
    100
}

fn call_transfer_function(_from: &String, _to: &String, _amount: &i64) {}
```

## Async Methods

Async trait methods are routed through `AsyncDynamicProxy`:

```rust
use dynamic_proxy::{dynamic_proxy, AsyncDynamicProxy, InvocationInfo};

pub struct AsyncRpc;

impl AsyncDynamicProxy for AsyncRpc {
    async fn call_async(&self, invocation: &mut InvocationInfo<'_>) {
        let id = invocation.get_arg_value::<String>(0);
        let user = fetch_user(id).await;
        invocation.set_return_value(user);
    }
}

#[dynamic_proxy(AsyncRpc)]
pub trait UserService {
    async fn get_user(&self, id: String) -> User;
}

pub struct User {
    pub id: String,
}

async fn fetch_user(id: &String) -> User {
    User { id: id.clone() }
}
```

## InvocationInfo

Every proxied method call is represented as:

```rust,ignore
pub struct InvocationInfo<'a> {
    pub func_name: &'a str,
    pub arg_names: &'a [&'a str],
    pub arg_values: &'a [Box<dyn Any + Send + Sync>],
    pub return_type: TypeId,
    pub return_value: Option<Box<dyn Any + Send + Sync>>,
}
```

Useful helpers:

```rust,ignore
let value = invocation.get_arg_value::<String>(0);
let value = invocation.get_arg_value_by_name::<String>("account_id");
let ty = invocation.get_arg_type(0);
invocation.set_return_value(result);
```

Checked variants are available when interceptors need to return their own
errors instead of panicking:

```rust,ignore
let value = invocation.try_get_arg_value::<String>(0)?;
let value = invocation.try_get_arg_value_by_name::<String>("account_id")?;
let ty = invocation.try_get_arg_type(0)?;
let result = invocation.try_take_return_value::<String>()?;
```

For non-unit return values, the interceptor must set `return_value` to exactly
the type expected by the trait method. If the value is missing or has the wrong
type, the generated method will panic with a message that includes the method
name and expected return type.

For methods returning `()`, no return value is required.

## Why `Any`?

The crate does not know the concrete argument or return types ahead of time.
`Box<dyn Any + Send + Sync>` is used as a local type-erased container so the
interceptor can inspect and downcast values at runtime.

For RPC, `Any` is not the wire format. Treat it as the boundary between the
typed Rust API and your transport-specific encoder:

- Downcast Rust values from `InvocationInfo`.
- Convert them to SQL parameters, JSON values, binary frames, or another
  protocol format.
- Decode the remote response.
- Put the typed result back with `set_return_value`.

This keeps `dynamic-proxy` transport-agnostic.

You can also model your encoder boundary explicitly with `RpcEncoder`:

```rust
use std::any::Any;
use dynamic_proxy::RpcEncoder;

pub struct JsonEncoder;

impl RpcEncoder for JsonEncoder {
    type EncodedValue = String;
    type Error = String;

    fn encode_arg(
        &self,
        name: &str,
        value: &(dyn Any + Send + Sync),
    ) -> Result<Self::EncodedValue, Self::Error> {
        if let Some(value) = value.downcast_ref::<String>() {
            return Ok(format!("\"{name}\":\"{value}\""));
        }
        Err(format!("unsupported argument `{name}`"))
    }
}
```

## Debugging Macro Expansion

The macro can print lightweight debug information during compilation in debug
builds. Set `DYNAMIC_PROXY_DEBUG=1` when running Cargo:

```sh
DYNAMIC_PROXY_DEBUG=1 cargo test
```

This writes to stderr only. It does not create log files or add runtime logging
dependencies.

## Payload Contract

Because this crate targets RPC-like calls, proxied arguments and return values
must be owned values that can safely move through async or threaded execution:

- `'static`
- `Send`
- `Sync`

Use owned payloads:

- `String` instead of `&str`
- `Vec<T>` instead of `&[T]`
- owned request/response structs instead of structs with borrowed fields

Borrowed arguments and borrowed return values are intentionally rejected at
compile time, unless they are `'static` (for example `&'static str`).

## Supported Trait Shapes

Supported:

- Sync methods through `DynamicProxy`
- Async methods through `AsyncDynamicProxy`
- Methods returning `()`
- Non-`Clone` return values
- `self`, `&self`, `&mut self` and smart pointer receivers like `Box<Self>` or
  `Arc<Self>`
- Methods with a default body: they keep it, and are not sent to the interceptor
- Generic interceptors like `#[dynamic_proxy(Rpc<String>)]`
- `unsafe` traits: the macro generates the `unsafe impl`, so you must make sure
  the interceptor upholds the contract of the trait
- Trait generics, lifetimes, and where clauses
- Identifier arguments like `value: String`. Raw identifiers are reported without
  the prefix: `r#type` becomes `type`

Rejected:

- Borrowed arguments and borrowed return values, except `'static` ones
- Methods without a `self` receiver
- Destructured or non-identifier arguments
- Required associated constants
- Required associated types

Associated items with defaults may remain on the trait, but the macro does not
generate custom associated item implementations.

## Generic Traits

```rust
use dynamic_proxy::{dynamic_proxy, DynamicProxy, InvocationInfo};

pub struct GenericRpc;

impl DynamicProxy for GenericRpc {
    fn call(&self, invocation: &mut InvocationInfo) {
        invocation.set_return_value(
            invocation.get_arg_value::<String>(0).clone()
        );
    }
}

#[dynamic_proxy(GenericRpc)]
pub trait Echo<T: 'static + Send + Sync> {
    fn echo(&self, value: T) -> T;
}

let rpc = GenericRpc;
assert_eq!(rpc.echo(String::from("hello")), "hello");
```

## Design Summary

`dynamic-proxy` captures a typed Rust method call and forwards it to an
interceptor. For RPC-like systems, the interceptor is responsible for turning
that invocation into a transport-specific request and turning the response back
into the method's expected Rust return type.
