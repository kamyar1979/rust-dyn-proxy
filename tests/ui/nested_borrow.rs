use dynamic_proxy::{dynamic_proxy, DynamicProxy, InvocationInfo};

struct Interceptor;

impl DynamicProxy for Interceptor {
    fn call(&self, _invocation: &mut InvocationInfo) {}
}

#[dynamic_proxy(Interceptor)]
trait NestedBorrow {
    fn arg(&self, value: Option<&str>);
    fn cow(&self, value: std::borrow::Cow<'_, str>);
    fn ret(&self) -> Vec<&str>;
}

fn main() {}
