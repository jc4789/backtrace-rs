//! Nocturne のスタックのたどり方：中核のライブラリー `core.NLIB` の `n_stack_trace`（Nocturne の
//! `user/runtime/include/nocturne/core/stack.h`、docs/nocturne-native-abi.md の §0「シャドウスタックとスタックの
//! 切り替え」）。シャドウスタックから戻りの番地を順に読むので、普通のスタックが壊れていてもたどれる。

use core::ffi::c_void;
use core::ptr;

#[link(name = "core")]
unsafe extern "C" {
    /// 呼んだ関数から外へ、戻りの番地を `addresses` に `count` 個まで書き、書いた数を返す。
    fn n_stack_trace(addresses: *mut u64, count: u64) -> u64;
    fn n_alloc(bytes: u64, align: u64, out: *mut *mut c_void) -> i64;
    fn n_free(ptr: *mut c_void);
}

#[derive(Clone)]
pub struct Frame {
    ip: *mut c_void,
}

unsafe impl Send for Frame {}
unsafe impl Sync for Frame {}

impl Frame {
    /// その呼び出しの戻りのアドレス。
    pub fn ip(&self) -> *mut c_void {
        self.ip
    }

    pub fn sp(&self) -> *mut c_void {
        ptr::null_mut()
    }

    /// 関数の先頭を引く口は §0 に無いので、戻りのアドレスを返す。
    pub fn symbol_address(&self) -> *mut c_void {
        self.ip
    }

    pub fn module_base_address(&self) -> Option<*mut c_void> {
        None
    }
}

struct HeapBuf {
    ptr: *mut u64,
}

impl Drop for HeapBuf {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { n_free(self.ptr.cast()) };
        }
    }
}

#[inline(always)]
fn emit(addrs: &[u64], cb: &mut dyn FnMut(&super::Frame) -> bool) {
    for &addr in addrs {
        if addr == 0 {
            continue;
        }
        let cx = super::Frame {
            inner: Frame {
                ip: ptr::without_provenance_mut(addr as usize),
            },
        };
        if !cb(&cx) {
            return;
        }
    }
}

/// 最初のフレームは `trace` を呼んだ関数の中の、`trace` の呼び出しの場所である（`trace` は常にインライン展開される）。
/// 呼び出しの間に C のフレームを挟まないので、`cb` のパニックはそのまま外へ巻き戻る。
#[inline(always)]
pub unsafe fn trace(cb: &mut dyn FnMut(&super::Frame) -> bool) {
    let mut stack = [0u64; 64];
    let n = unsafe { n_stack_trace(stack.as_mut_ptr(), stack.len() as u64) } as usize;
    if n < stack.len() {
        emit(&stack[..n], cb);
        return;
    }

    let mut cap: usize = 128;
    let mut best = HeapBuf { ptr: ptr::null_mut() };
    let mut best_len: usize = 0;

    loop {
        let Some(bytes) = cap.checked_mul(core::mem::size_of::<u64>()) else {
            break;
        };
        let mut raw: *mut c_void = ptr::null_mut();
        if unsafe { n_alloc(bytes as u64, core::mem::align_of::<u64>() as u64, &mut raw) } < 0
            || raw.is_null()
        {
            break;
        }
        let buf = HeapBuf { ptr: raw.cast::<u64>() };
        let got = unsafe { n_stack_trace(buf.ptr, cap as u64) } as usize;
        best = buf;
        best_len = got.min(cap);
        if got < cap {
            break;
        }
        match cap.checked_mul(2) {
            Some(next) => cap = next,
            None => break,
        }
    }

    if !best.ptr.is_null() {
        let slice = unsafe { core::slice::from_raw_parts(best.ptr, best_len) };
        emit(slice, cb);
    } else {
        emit(&stack[..n.min(stack.len())], cb);
    }
}
