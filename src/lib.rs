pub use dynamic_proxy_macros::dynamic_proxy;
pub use dynamic_proxy_types::{
    AsyncDynamicProxy, DynamicProxy, InvocationError, InvocationInfo, RpcEncoder,
};

/// Compiles and runs the README examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
