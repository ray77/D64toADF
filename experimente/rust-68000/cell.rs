//! Stichprobe: Welchen Code erzeugt rustc für den originalen 68000?
//!
//! RUSTC_BOOTSTRAP=1 rustc --edition 2021 --target m68k-unknown-none-elf \
//!     -C target-cpu=M68000 -C opt-level=3 -C panic=abort --emit=asm cell.rs
//!
//! Die wenigen Grundbausteine von `core` stehen hier selbst, weil für dieses Ziel
//! keine fertige Standardbibliothek ausgeliefert wird.

#![feature(no_core, lang_items, intrinsics, auto_traits, rustc_attrs)]
#![allow(internal_features, dead_code)]
#![no_core]
#![crate_type = "lib"]
#[lang = "pointee_sized"] pub trait PointeeSized {}
#[lang = "meta_sized"] pub trait MetaSized: PointeeSized {}
#[lang = "sized"] pub trait Sized: MetaSized {}
#[lang = "copy"] pub trait Copy {}
#[lang = "legacy_receiver"] pub trait LegacyReceiver {}
impl<T: PointeeSized> LegacyReceiver for &T {}
#[lang = "destruct"] pub trait Destruct: PointeeSized {}
#[lang = "freeze"] unsafe auto trait Freeze {}
impl Copy for u8 {}
impl Copy for u16 {}
impl Copy for isize {}
impl Copy for bool {}
impl<T: PointeeSized> Copy for *const T {}
impl<T: PointeeSized> Copy for *mut T {}
#[lang = "sub"] pub trait Sub<Rhs = Self> { type Output; fn sub(self, rhs: Rhs) -> Self::Output; }
impl Sub for u16 { type Output = u16; fn sub(self, rhs: u16) -> u16 { self - rhs } }
#[lang = "eq"] pub trait PartialEq<Rhs: PointeeSized = Self>: PointeeSized { fn eq(&self, o: &Rhs) -> bool; fn ne(&self, o: &Rhs) -> bool; }
impl PartialEq for u16 { fn eq(&self, o: &u16) -> bool { *self == *o } fn ne(&self, o: &u16) -> bool { *self != *o } }
#[rustc_intrinsic] pub const unsafe fn offset<Ptr, Delta>(dst: Ptr, offset: Delta) -> Ptr;

// Eine 8x8-Zelle in vier verschachtelte Bitplanes schreiben (32 Bytes, Zeilenabstand 44).
#[no_mangle]
pub unsafe extern "C" fn draw_cell(mut src: *const u8, mut dst: *mut u8) {
    let mut n: u16 = 32;
    while n != 0 {
        *dst = *src;
        src = offset(src, 1isize);
        dst = offset(dst, 44isize);
        n = n - 1;
    }
}
