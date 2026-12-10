mod sys {
    extern "C" {
        pub fn c_abs(x: i32) -> i32;
    }
}

pub fn abs(x: i32) -> i32 {
    unsafe { sys::c_abs(x) }
}

pub fn slow(x: i32) -> i32 {
    x.abs()
}

/// Calls `libc::$fn`, as mio and socket2 do.
macro_rules! syscall {
    ($fn: ident ( $($arg: expr),* $(,)* ) ) => {{
        let res = unsafe { libc::$fn($($arg, )*) };
        if res < 0 { Err(std::io::Error::last_os_error()) } else { Ok(res) }
    }};
}

pub fn open_it(path: *const i8) -> std::io::Result<i32> {
    syscall!(open(path, 0))
}
