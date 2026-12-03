//! Synchronization primitives the ESP8266 lacks in hardware: interrupt-masking
//! critical sections and the atomic load/store helpers LLVM calls.

/// The lx106 core has no compare-and-swap, so the target spec disables CAS and
/// Embassy falls back to critical sections, implemented here by raising the
/// interrupt level to 15 (what the Arduino core's `xt_rsil(15)` does). On the
/// host, the `critical-section` crate's `std` implementation is used instead.
#[cfg(target_os = "none")]
mod critical_section_impl {
    use critical_section::RawRestoreState;

    struct InterruptCriticalSection;
    critical_section::set_impl!(InterruptCriticalSection);

    unsafe impl critical_section::Impl for InterruptCriticalSection {
        unsafe fn acquire() -> RawRestoreState {
            let state: u32;
            unsafe { core::arch::asm!("rsil {0}, 15", out(reg) state) };
            state
        }

        unsafe fn release(state: RawRestoreState) {
            unsafe { core::arch::asm!("wsr.ps {0}", "rsync", in(reg) state) };
        }
    }
}

/// LLVM's Xtensa backend turns atomic loads and stores into `__atomic_*`
/// library calls on cores without the S32C1I instruction, and nothing in the
/// ESP8266 toolchain provides them. The ESP8266 has a single core, so an
/// aligned load or store is already atomic; the call itself keeps the
/// compiler from reordering memory accesses around it.
#[cfg(target_os = "none")]
mod atomics {
    macro_rules! load_store {
        ($load:ident, $store:ident, $ty:ty) => {
            #[unsafe(no_mangle)]
            unsafe extern "C" fn $load(ptr: *const $ty, _ordering: i32) -> $ty {
                unsafe { ptr.read_volatile() }
            }

            #[unsafe(no_mangle)]
            unsafe extern "C" fn $store(ptr: *mut $ty, value: $ty, _ordering: i32) {
                unsafe { ptr.write_volatile(value) }
            }
        };
    }

    load_store!(__atomic_load_1, __atomic_store_1, u8);
    load_store!(__atomic_load_2, __atomic_store_2, u16);
    load_store!(__atomic_load_4, __atomic_store_4, u32);
}
