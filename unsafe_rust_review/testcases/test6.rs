// Copyright 2026 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#![feature(allocator_api)]

use core::alloc::{AllocError, Allocator, Layout};
use core::mem::{align_of, size_of};
use core::ptr::NonNull;

/// A zero-sized custom allocator.
#[derive(Copy, Clone)]
pub struct CustomAlloc;

unsafe impl Allocator for CustomAlloc {
    fn allocate(&self, _layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        Err(AllocError)
    }

    unsafe fn deallocate(&self, _ptr: NonNull<u8>, _layout: Layout) {}
}

pub trait AbiCompatibleWith<T> {}

// Only Box<T, Global> has a documented pointer/null-pointer-optimization
// guarantee; CustomAlloc is a 1-ZST, but Option<Box<T, CustomAlloc>> layout is
// unspecified.
impl<T> AbiCompatibleWith<*mut T> for Option<Box<T, CustomAlloc>> {}

// Sanity check asserting current compiler representation inside a const item.
const _: () = {
    type B = Box<String, CustomAlloc>;
    assert!(size_of::<Option<B>>() == size_of::<*mut String>());
    assert!(align_of::<Option<B>>() == align_of::<*mut String>());
    let x: Option<B> = None;
    let y: usize = unsafe { core::mem::transmute(x) };
    assert!(y == 0);
};
