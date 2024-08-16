use quinn::{TransportConfig, VarInt};
use std::sync::{Arc, LazyLock};

const DEFAULT_MAX_BIDI: VarInt = VarInt::from_u32(1024);
const DEFAULT_MAX_UNI: VarInt = VarInt::from_u32(0);

pub static DEFAULT_TRANSPORT_CONFIG: LazyLock<Arc<TransportConfig>> = LazyLock::new(|| {
    let mut transport = TransportConfig::default();
    transport.max_concurrent_bidi_streams(DEFAULT_MAX_BIDI);
    transport.max_concurrent_uni_streams(DEFAULT_MAX_UNI);
    Arc::new(transport)
});
