use dynamic_proxy::{dynamic_proxy, DynamicProxy, InvocationInfo};

struct Interceptor;

impl DynamicProxy for Interceptor {
    fn call(&self, _invocation: &mut InvocationInfo) {}
}

struct Other;

#[dynamic_proxy(Interceptor, Other)]
trait ExtraInterceptor {
    fn call(&self);
}

fn main() {}
