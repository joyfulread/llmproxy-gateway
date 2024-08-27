use std::num::NonZeroUsize;
pub use tokio_crate::*;

/// Initialize tokio runtime.
///
/// If `workers` is 0, that uses all available_parallelism.
///
/// If `workers` is 1, by default uses current thread runtime.
pub fn init_runtime(workers: usize) -> std::io::Result<runtime::Runtime> {
    match workers {
        0 => {
            let n_cpu =
                std::thread::available_parallelism().unwrap_or(NonZeroUsize::new(1).unwrap());
            runtime::Builder::new_multi_thread()
                .enable_all()
                .worker_threads(n_cpu.get())
                .build()
        }
        1 => runtime::Builder::new_current_thread().enable_all().build(),
        n => runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(n)
            .build(),
    }
}
