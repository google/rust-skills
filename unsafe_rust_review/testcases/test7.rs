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

use core::ffi::c_void;

#[repr(C)]
pub struct MyMsg {
    _data: u64,
}

#[repr(C)]
pub struct Ctx {
    _flags: u32,
}

pub trait IsMyMsg {
    /// # Safety-usable invariant
    ///
    /// Returns a non-null, aligned pointer to a live, initialized `MyMsg`
    /// valid for reads for the borrow lifetime of `self`.
    fn as_raw(&self) -> *const c_void;
}

impl IsMyMsg for MyMsg {
    fn as_raw(&self) -> *const c_void {
        self as *const Self as *const c_void
    }
}

unsafe extern "C" {
    /// # Safety
    ///
    /// - `msg` must be a non-null, properly aligned pointer to a live, initialized `MyMsg`.
    /// - `ctx` must be a non-null, properly aligned pointer to a live, initialized `Ctx`.
    /// - Both pointees must remain live and unmutated for the duration of the call; the callee
    ///   does not retain either pointer after returning.
    fn ffi_process(msg: *const c_void, ctx: *const Ctx);
}

pub fn process_concise(msg: &MyMsg, ctx: &Ctx) {
    // SAFETY: `msg` (`MyMsg` via `IsMyMsg`'s `# Safety-usable invariant`) and
    // `ctx` are valid, non-null pointers for this call; `ffi_process` does not
    // retain either pointer.
    unsafe { ffi_process(msg.as_raw(), ctx as *const Ctx) };
}

pub fn process_incomplete(msg: &MyMsg, ctx: &Ctx) {
    // SAFETY: `msg` is a `MyMsg`.
    unsafe { ffi_process(msg.as_raw(), ctx as *const Ctx) };
}
