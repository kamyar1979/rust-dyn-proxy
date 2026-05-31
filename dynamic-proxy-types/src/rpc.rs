use std::any::Any;

pub trait RpcEncoder {
    type EncodedValue;
    type Error;

    fn encode_arg(
        &self,
        name: &str,
        value: &(dyn Any + Send + Sync),
    ) -> Result<Self::EncodedValue, Self::Error>;
}
