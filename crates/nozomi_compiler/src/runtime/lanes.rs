
// ---- SIMD types

use std::simd::cmp::SimdPartialEq;
use std::simd::num::SimdInt;
use std::simd::{Mask, Simd, SimdElement};

/// `f32x8` is `Lanes<f32, 8>`.
#[derive(Clone, Copy)]
pub struct Lanes<T: SimdElement, const N: usize>(Simd<T, N>);
/// `boolx8` is `Flags<8>`.
#[derive(Clone, Copy)]
pub struct Flags<const N: usize>(Mask<i8, N>);

#[inline(always)]
pub fn lanes_all<T: SimdElement, const N: usize>(x: T) -> Lanes<T, N> { Lanes(Simd::splat(x)) }
#[inline(always)]
pub fn lanes_load<T: SimdElement, const N: usize>(items: &[T], at: usize, place: &str) -> Lanes<T, N> {
    match items.len().checked_sub(N) {
        // SAFETY: there are N items from here on.
        Some(last) if at <= last => Lanes(unsafe { items.as_ptr().add(at).cast::<Simd<T, N>>().read_unaligned() }),
        _ => out_of_bounds_part(at, N, items.len(), place),
    }
}
#[cold]
#[inline(never)]
fn out_of_bounds_part(at: usize, count: usize, len: usize, place: &str) -> ! {
    trap(&format!("the {count} items from index {at} on are out of bounds for length {len}"), place)
}

/// Lanes whose comparison has a mask of any size, which becomes one of bytes.
pub trait Compared<const N: usize>: SimdElement {
    fn equal(a: Simd<Self, N>, b: Simd<Self, N>) -> Mask<i8, N>;
}
macro_rules! compared { ($($t:ident)*) => { $(
    impl<const N: usize> Compared<N> for $t {
        #[inline(always)] fn equal(a: Simd<$t, N>, b: Simd<$t, N>) -> Mask<i8, N> { a.simd_eq(b).cast() }
    }
)* } }
compared!(i8 i16 i32 i64 u8 u16 u32 u64 f32 f64);
#[inline(always)]
pub fn lanes_equal<T: Compared<N>, const N: usize>(a: Lanes<T, N>, b: Lanes<T, N>) -> Flags<N> { Flags(T::equal(a.0, b.0)) }

impl<const N: usize> std::ops::BitAnd for Flags<N> {
    type Output = Self;
    #[inline(always)] fn bitand(self, o: Self) -> Self { Flags(self.0 & o.0) }
}
impl<const N: usize> std::ops::BitOr for Flags<N> {
    type Output = Self;
    #[inline(always)] fn bitor(self, o: Self) -> Self { Flags(self.0 | o.0) }
}
impl<const N: usize> std::ops::Not for Flags<N> {
    type Output = Self;
    #[inline(always)] fn not(self) -> Self { Flags(!self.0) }
}
#[inline(always)]
pub fn lanes_any<const N: usize>(x: Flags<N>) -> bool {
    // LLVM would make a bit mask first, which takes ARM many instructions.
    #[cfg(target_arch = "aarch64")]
    if N >= 16 {
        let bytes = x.0.to_simd().to_array();
        let (parts, _) = bytes.as_chunks::<16>();
        let any = parts.iter().fold(Simd::splat(0i8), |any, part| any | Simd::from_array(*part));
        // SAFETY: every ARM processor of 64 bits has NEON.
        return unsafe { std::arch::aarch64::vmaxvq_u8(any.cast::<u8>().into()) } != 0;
    }
    x.0.any()
}

/// The places that are true: one bit for each lane, `1 << shift` bits apart.
pub struct Places { bits: u64, shift: u32 }
impl Iterator for Places {
    type Item = usize;
    #[inline(always)]
    fn next(&mut self) -> Option<usize> {
        if self.bits == 0 { return None }
        let place = self.bits.trailing_zeros() >> self.shift;
        self.bits &= self.bits - 1;
        Some(place as usize)
    }
}
#[inline(always)]
pub fn lanes_each_place<const N: usize>(x: Flags<N>) -> Places {
    // ARM has no instruction that takes one bit of each byte, but it can halve
    // sixteen bytes to four bits each.
    #[cfg(target_arch = "aarch64")]
    if N == 16 {
        use std::arch::aarch64::*;
        // SAFETY: every ARM processor of 64 bits has NEON, and both types are
        // 16 bytes.
        let bits = unsafe {
            let bytes: uint16x8_t = std::mem::transmute_copy(&x.0.to_simd());
            vget_lane_u64::<0>(vreinterpret_u64_u8(vshrn_n_u16::<4>(bytes)))
        };
        return Places { bits: bits & 0x1111_1111_1111_1111, shift: 2 };
    }
    Places { bits: x.0.to_bitmask(), shift: 0 }
}
#[inline(always)]
pub fn lanes_places<const N: usize>(x: Flags<N>) -> Vector<usize> { lanes_each_place(x).collect() }
