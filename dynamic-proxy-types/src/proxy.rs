use crate::InvocationInfo;

pub trait DynamicProxy {
    fn call(&self, invocation: &mut InvocationInfo);
}

pub trait AsyncDynamicProxy {
    fn call_async(&self, invocation: &mut InvocationInfo) -> impl std::future::Future<Output = ()> + Send;
}
