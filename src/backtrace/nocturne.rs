//! Nocturne のスタックのたどり方：中核のライブラリーの `n_unwind_capture` と `n_unwind_step`（Nocturne の
//! docs/nocturne-native-abi.md の §0「例外の受け渡し」）。巻き戻しのコードは、イメージの巻き戻しの表の記録だけを
//! 読んでフレームを一つずつ外へ戻す。`core.NLIB` はどのイメージもリンクの入力にするので、`#[link]` は要らない。

use core::ffi::c_void;
use core::ptr;

/// 一つのフレームの、呼び出しの場所での状態（§0 の `struct n_unwind_frame`）。
#[allow(non_camel_case_types)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct n_unwind_frame {
    rip: u64,
    rsp: u64,
    rbx: u64,
    rbp: u64,
    r12: u64,
    r13: u64,
    r14: u64,
    r15: u64,
}

unsafe extern "C" {
    /// 呼んだ関数の、その呼び出しの直後の状態を書く。
    fn n_unwind_capture(frame: *mut n_unwind_frame);
    /// `frame` を一つ外のフレームの状態に書き換える。記録の無いアドレスでは負の結果コードを返し、`frame` を変えない。
    fn n_unwind_step(frame: *mut n_unwind_frame) -> i64;
}

#[derive(Clone)]
pub struct Frame {
    ip: *mut c_void,
    sp: *mut c_void,
}

unsafe impl Send for Frame {}
unsafe impl Sync for Frame {}

impl Frame {
    /// その呼び出しの戻りのアドレス。
    pub fn ip(&self) -> *mut c_void {
        self.ip
    }

    pub fn sp(&self) -> *mut c_void {
        self.sp
    }

    /// 関数の先頭を引く口は §0 に無い（記録の範囲は、`rsp` の深さごとに分かれていて関数の先頭とは限らない）ので、
    /// 戻りのアドレスを返す。
    pub fn symbol_address(&self) -> *mut c_void {
        self.ip
    }

    pub fn module_base_address(&self) -> Option<*mut c_void> {
        None
    }
}

/// 最初のフレームは `trace` を呼んだ関数の中の、`trace` の呼び出しの場所である（`n_unwind_capture` は呼んだ関数の
/// 状態を書き、`trace` は常にインライン展開される）。記録の無いアドレス（スレッドの最初のフレームを含む）で止まる。
/// 呼び出しの間に C のフレームを挟まないので、`cb` のパニックはそのまま外へ巻き戻る。
#[inline(always)]
pub unsafe fn trace(cb: &mut dyn FnMut(&super::Frame) -> bool) {
    let mut frame = n_unwind_frame::default();
    unsafe { n_unwind_capture(&mut frame) };
    loop {
        let cx = super::Frame {
            inner: Frame {
                ip: ptr::without_provenance_mut(frame.rip as usize),
                sp: ptr::without_provenance_mut(frame.rsp as usize),
            },
        };
        if !cb(&cx) {
            return;
        }
        if unsafe { n_unwind_step(&mut frame) } < 0 {
            return;
        }
    }
}
