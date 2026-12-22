---
name: avoiding-unsafe-rust
description: >-
  Guides Rust authors in eliminating or minimizing `unsafe` code during design,
  implementation, and pre-review refactoring without sacrificing soundness or
  necessary performance. Covers safe `std` replacements, vetted crates
  (`zerocopy`, `rustix`, `memmap2`, `smallvec`), C-ABI FFI
  boundary hygiene (nullable/owned `Option` pointer types, `MaybeUninit`, RAII,
  handle tables), concurrency and `Send`/`Sync` discipline, and process-global
  env mutation. Use when authoring new Rust code that might need `unsafe`,
  auditing a change to reduce `unsafe`, wrapping OS syscalls or C APIs, casting
  bytes/structs, or addressing review feedback to avoid `unsafe`. Don't use for
  verifying safety proofs and `// SAFETY:` comments on unavoidable `unsafe` (use
  `unsafe-rust-review`).
---

# Avoiding Unsafe Rust

Write safe Rust by default, reach for vetted abstractions before hand-rolling
`unsafe`, and keep any remaining `unsafe` as small, typed, and sound as
possible. Never trade a real `unsafe` block for a broken "safe" abstraction —
every replacement below lists the exact soundness preconditions that must hold.

## Workflow: Pre-Write & Pre-Review Audit

Run this pass before introducing `unsafe` or before sending a change for review:

1.  **Question whether `unsafe` is needed at all.** Check the quick decision
    table below: can `std`, a pure-Rust redesign, or a vetted dependency replace
    it?
2.  **Confine unavoidable `unsafe` to the boundary.** Put core logic in modules
    with `#![forbid(unsafe_code)]`, validate inputs once at the FFI/OS boundary,
    and wrap raw resources in RAII types so `unsafe` does not leak into callers
    or tests.
3.  **Check performance claims.** Do not add `get_unchecked`,
    `from_utf8_unchecked`, `MaybeUninit`, `ptr::add`, or JNI critical pinning
    speculatively; write safe code first and introduce `unsafe` only when a
    benchmark shows a real bottleneck. Conversely, when reviewing or removing
    *existing* `unsafe`, still suggest the safe alternative so the author or
    reviewer can weigh the trade-off, **but do not claim it is zero-cost without
    checking**: flag potential runtime costs (allocations, locks, copies,
    virtual dispatch, or unelided `unreachable!`/bounds checks) and suggest
    checking optimized disassembly or a benchmark when on a warm/hot path.
4.  **Audit every remaining `unsafe` site for soundness.** For any `unsafe` that
    genuinely must stay, load the `unsafe-rust-review` skill to verify proof
    obligations and write complete `// SAFETY:` / `# Safety` documentation.

## Quick Decision Table

If you are about to write... | Prefer instead | Key soundness caveat
:--- | :--- | :---
`libc::*` POSIX/OS syscalls or manual `extern "C"` OS bindings | `std` (`chroot`, `UnixStream`, `FileExt::read_at`, `BorrowedFd::try_clone_to_owned`, `OwnedFd`) → `rustix` / `memmap2` | Inside `CommandExt::pre_exec`, pass only pre-built `&CStr` (never `&Path`/`&str` that can heap-allocate).
Raw `*const T` / `*mut T` / `*mut *mut T` in `extern "C"` exports | `Option<&T>`, `Option<&mut T>` (initialized), `Option<Box<T>>`, or `Option<&mut MaybeUninit<T>>` (uninitialized out-params, plus handle tables for opaque handles) | Never use `Option<&mut T>` if C may alias arguments or pass uninitialized memory (use `Option<&mut MaybeUninit<T>>` + `write` for all uninitialized out-params).
`unsafe trait Pod`, `read_unaligned`, `from_raw_parts(&x as *const u8, ...)` | `zerocopy` (`FromBytes`/`IntoBytes`/`FromZeros`/`Unaligned`) or `to_le_bytes`/`from_ne_bytes`/`first_chunk` | Never derive transparent-wrapper traits (e.g., `bytemuck::TransparentWrapper`) on newtypes with extra safety invariants.
`std::mem::zeroed()` or `Box::new_zeroed().assume_init()` | Struct literal / `Default`, or `T::new_box_zeroed()?` (`zerocopy::FromZeros`) | Returning a zeroed struct/union by value does not guarantee padding or inactive bytes stay zeroed; if C `memcmp`s or hashes all bytes, zero in place (`FromZeros::zero`, `new_box_zeroed`, or `ptr::write_bytes`) and pass by pointer.
`std::mem::transmute` for enums or callback/ref-to-ptr shims | `match` / `num_enum` / `open_enum`, safe conversion traits, or matching callback type aliases | For integer-to-enum conversions, handle unknown discriminants explicitly (e.g., return `Option<Self>`); an invalid Rust `enum` value is already UB before `match`.
`NonNull::new_unchecked(Box::into_raw(b))`, `NonNull::as_ref`, `ptr::offset_from` | `Box::into_non_null(b)` (Rust 1.99+), `NonNull::as_ptr`, `ptr.addr().checked_sub(base.addr())`, `ptr::slice_from_raw_parts_mut` | Keep `ptr::add` when profiled hot loops rely on `inbounds` optimization; use `wrapping_add` / `wrapping_byte_add` for cold address math, logging, or mmap/MMIO offsets.
`unsafe impl Send` / `Sync` | Let the compiler auto-derive; redesign ownership (`&mut self`, `Mutex`, `Arc`) instead of raw-pointer `Send` wrappers | Never wrap `&!Sync` in a `Send` raw-pointer newtype to satisfy `+ Send` async futures.
`read_volatile` / `write_volatile` on shared RAM, or `static mut` | `AtomicU64` / `AtomicU32` / `&[AtomicU8]` with uniform width and proper ordering; `Atomic*` / `OnceLock` / `LazyLock` | Keep `read_volatile` / `write_volatile` for **MMIO hardware registers**; never mix atomic widths on overlapping bytes.
`std::env::set_var` / `remove_var` (unsafe in Rust 2024) | Inject config via parameters, options structs, or an env-lookup closure; use `Command::env` for child processes | Never mutate process-global env when other threads (including C/C++ runtime threads) may exist.

## 1. C-ABI / FFI Boundary Hygiene

Even when a C ABI is unavoidable, most `unsafe` in FFI crates comes from
leaking raw pointers into internal Rust code or expressing C ownership manually.

-   **Convert raw pointers once at the outer `extern "C"` boundary.** Validate
    nullness, alignment, and lengths in a thin `ffi.rs` entry point, build
    `&[T]`, `&mut [T]`, `&str`, or `Option<&T>` once, and pass safe Rust types
    into `#![forbid(unsafe_code)]` core modules. Do not propagate raw pointers
    into private `unsafe fn` helpers deep inside business logic, and do not
    hide raw pointer dereferences behind non-`unsafe` utility wrappers.
-   **Encode nullable and owned pointers in `extern "C"` signatures.** Under
    null-pointer optimization, `Option<&T>`, `Option<&mut T>`, and
    `Option<Box<T>>` match C `T*` ABI (`None` = `NULL`) while keeping safe Rust
    callers and null checks sound:
    -   **Aliasing constraint**: Do not take `Option<&mut T>` alongside another
        `Option<&T>` or `Option<&mut T>` if C callers are permitted to pass
        aliased pointers (such as in-place `foo(buf, buf)`).
    -   **Uninitialized C out-parameters**: Use `Option<&mut MaybeUninit<T>>`
        and call safe `out.write(...)` uniformly for every uninitialized C
        out-parameter (`T out; foo(&out);`). Assigning `*out = val` through
        `Option<&mut T>` drops the previous value in place—which is immediate UB
        whenever `T` has drop glue (e.g., `Option<Box<T>>`) or gains a `Drop`
        field later—whereas `MaybeUninit<T>` has zero runtime cost and never
        reads or drops the prior bytes.
    -   **Optional value returns**: Prefer returning a `#[repr(C)]` struct by
        value (with all fields initialized to valid values when absent) over
        writing through nullable `*mut T` out-pointers.
-   **Use handle tables instead of raw pointer-as-integer handles.** Across C
    or JNI boundaries, do not pass `Box::into_raw(b) as i64` and reconstruct
    with `Box::from_raw`, which turns stale or forged IDs into UAF/double-free.
    Store values in a `LazyLock<Mutex<HashMap<i64, T>>>` or generational slab
    and pass opaque integer keys so duplicate or unknown keys fail safely.
-   **Shrink the FFI surface and lifecycle boilerplate**:
    -   Wrap raw C handles immediately in a single RAII struct (`Drop`) rather
        than duplicating `unsafe { free_fn(...) }` across error branches and
        tests.
    -   Return immutable metadata once at creation (or via out-struct) and cache
        it as plain Rust fields instead of making repeated `unsafe` FFI getter
        calls.
    -   Prefer caller-allocated retry buffers (or owned RAII handles for async
        DMA/IO) over transferring `ManuallyDrop<Vec<T>>` across FFI or borrowing
        slices across asynchronous boundaries.
    -   Replace `unsafe extern "C" fn` function-pointer arguments to internal
        helpers with a closed Rust enum dispatching to concrete functions.
    -   Prefer returning updated status flags from FFI methods over invoking
        raw `extern "C" fn(*mut c_void, ...)` push callbacks when polling works.
    -   Do not implement `Deref` / `DerefMut` on opaque C handle wrappers if
        callers only pass the handle by ownership or borrow; exposing `&mut C`
        invites `mem::swap` corruption and aliasing UB.
    -   Do not add speculative `unsafe extern "C"` helpers with no production
        callers, and omit stub callbacks when C already null-checks optional
        callback slots.
-   **`safe fn` inside `unsafe extern "C"`.** Mark a foreign function
    `safe fn` (supported in `unsafe extern` blocks across all editions since
    Rust 1.82) only when it is unconditionally sound for **every** type-valid
    argument value in **every** thread and initialization state (no pointer
    dereference preconditions, no data races on globals, no unwinding across
    `"C"`). This centralizes the proof on the declaration rather than
    eliminating it.

## 2. OS / POSIX Syscalls, File Descriptors & `mmap`

Avoid writing raw `libc::*` calls or manual `unsafe extern "C"` OS bindings:

1.  **Check `std` first**:
    -   Filesystem / FD duplication: `std::os::unix::fs::chroot`,
        `std::os::unix::fs::FileExt::{read_at, write_all_at}` (instead of
        `libc::pread`/`pwrite`), `BorrowedFd::try_clone_to_owned()` (duplicates
        with `F_DUPFD_CLOEXEC` instead of `libc::fcntl` + `from_raw_fd`), and
        `std::fs::File::from(owned_fd)` + `metadata()` / `Read` / `Write`.
    -   Networking: `std::os::unix::net::{UnixStream, UnixListener}` instead of
        raw `libc::send`, `libc::recv`, and `libc::listen`.
    -   Threads & stack sizing: `std::thread::Builder::new().stack_size(...)`
        instead of manual stack switching (`psm::on_stack`), and
        `std::thread::spawn` / `std::process::Command` instead of `libc::fork`
        without `exec` in a multithreaded process (which risks mutex/allocator
        deadlocks).
    -   Process memory inspection: `/proc/self/mem` with `FileExt::read_exact_at`
        (or `process_vm_readv`) instead of parsing `/proc/self/maps` and calling
        `slice::from_raw_parts` on raw addresses.
2.  **Use safe I/O-safe POSIX crates (`rustix`, `memmap2`)** for
    syscalls `std` does not cover (`openat`, `fstat`/`fstatat`, `fcntl`,
    `fallocate`, `waitid`/`waitpid`, `pipe`, `prctl`, `mount`,
    `getrlimit`/`setrlimit`, `mmap`).
    -   **`CommandExt::pre_exec` async-signal-safety**: `pre_exec` itself
        remains `unsafe`. Inside the closure, pass only pre-built `&CStr`
        values prepared before `fork()`—passing `&Path`, `&str`, or `&[u8]` to
        wrapper crates (for example, `rustix::path::Arg` on long paths) can
        heap-allocate a `CString` and deadlock after `fork()`. Avoid panics,
        formatting, locking, and dropping heap allocations inside `pre_exec`.
        When you only need a new Linux mount namespace without `fork`+`exec`,
        prefer `std::thread::spawn` + `rustix::thread::unshare_unsafe`
        (`rustix` 1.1+; with `UnshareFlags::NEWNS`, never `UnshareFlags::FILES`
        across shared fd tables) over `pre_exec` to avoid post-fork async-signal-safety hazards.
3.  **Expose I/O-safety traits, not `RawFd`.** Implement `std::os::fd::AsFd`
    and `From<Wrapper> for OwnedFd` on descriptor-owning types, and wrap new
    raw descriptors in `OwnedFd` immediately so `Drop` replaces manual
    `libc::close`. Do not call `OwnedFd::from_raw_fd` inside a safe `pub fn`
    when sole ownership of the descriptor depends on unverified external or
    process-wide invariants (keep it `unsafe fn` or private to the trusted
    constructor). Remember that `AsFd` guarantees an open descriptor, **not**
    that a file is immutable or non-truncatable under `mmap`.
4.  **Avoid `mmap` on regular host files.** Regular files can be truncated
    externally, causing `SIGBUS` UB and violating Rust immutability. Use
    `FileExt::read_at` / `write_all_at` for regular files and restrict `mmap`
    to dedicated character/DAX devices or cases where external mutation is
    impossible. Do not assume `sysconf(_SC_PAGESIZE)` alignment makes
    `mmap(MAP_FIXED)` safe on an arbitrary `&File`—filesystems such as
    `hugetlbfs` can round `offset`/`len` up to the huge-page size even without
    `MAP_HUGETLB`, clobbering adjacent mappings. Note that `read_at` is not
    atomic across concurrent writers, so protocols like seqlocks still need
    framing/retry validation.

## 3. Byte Casting, Zero-Init, `transmute` & Memory Layout

-   **Byte reinterpretation (`zerocopy` / `std`)**:
    -   For fixed-width integer decoding, use `bytes.get(..4)?.try_into()` +
        `u32::from_le_bytes` (or `slice::first_chunk`) instead of
        `ptr.cast::<u32>().read_unaligned()`.
    -   For structured wire/header types, replace hand-rolled `unsafe trait Pod`
        and `slice::from_raw_parts(&hdr as *const _ as *const u8, ...)` with
        `#[derive(zerocopy::FromBytes, IntoBytes, Unaligned)]`, which verifies
        padding, alignment, and bit-pattern validity at compile time.
    -   **Transparent-wrapper soundness boundary**: If a codebase uses
        `bytemuck`, only derive `bytemuck::TransparentWrapper` on
        `#[repr(transparent)]` types that impose **no** safety invariants beyond
        the wrapped field (and do not restrict mutability, pinning, or
        `Send`/`Sync` relative to it). Because `wrap`/`wrap_ref` are public safe
        functions, deriving it on an invariant-bearing wrapper lets safe code
        forge invalid instances and causes UB.
-   **Zero-initialization**:
    -   Replace `unsafe { std::mem::zeroed() }` on structs of primitives and
        raw pointers with explicit struct literals (`0`, `ptr::null_mut()`) or
        `Default`.
    -   For large heap-allocated zeroed structs (avoiding stack temporaries),
        use `<T as zerocopy::FromZeros>::new_box_zeroed()?`
        (`T::new_box_zeroed()?`, which returns `Result<Box<T>, AllocError>`)
        instead of `Box::new_zeroed().assume_init()`.
    -   **C unions and padding bytes**: Initializing a single union variant with
        a literal leaves trailing/inactive bytes and padding uninitialized. That
        is fine if C only reads the active variant; if C `memcmp`s or hashes the
        whole object, returning a zeroed value by value
        (`FromZeros::new_zeroed()` or `MaybeUninit::zeroed()`) does **not**
        guarantee padding bytes stay zeroed across the return/move. Zero **in
        place** at the destination instead—using
        `zerocopy::FromZeros::zero(&mut dst)`, `T::new_box_zeroed()?`, or
        `ptr::write_bytes` on the destination—and pass a pointer/reference
        without moving by value.
-   **Avoid `std::mem::transmute`**:
    -   Integer-to-enum: write an explicit `match` returning `Option<Self>`, or
        use `num_enum` / `open_enum`.
    -   Callback type mismatches: define callback type aliases using the same
        struct type rather than transmuting function pointers.
-   **Aligned heap buffers, `MaybeUninit` & `ManuallyDrop`**:
    -   Replace manual `std::alloc::alloc_zeroed` + `dealloc` aligned buffers
        with a `#[repr(C, align(N))]` element type in `Vec`/`Box` (when `N` is
        constant), or an over-allocated `Vec<u8>` sliced at
        `buf.as_ptr().align_offset(align)` wrapped in a non-resizing struct
        that verifies `align.is_power_of_two()` and `offset != usize::MAX`.
    -   Replace manual `MaybeUninit` / `ptr::copy_nonoverlapping` shifting and
        copying with `slice::copy_from_slice`, `first_chunk_mut`,
        `rotate_left`/`rotate_right`, `VecDeque::with_capacity`, or `SmallVec`
        (which also collapses duplicated stack-array + heap-`Vec` `unsafe`
        branches).
    -   For delayed initialization of an `Unpin` field, use `Option<T>` instead
        of `MaybeUninit<T>` + `assume_init_mut`/`assume_init_drop`.
    -   To move fields out of `self` without `ManuallyDrop` + `ptr::read`: if
        `Self` does not itself implement `Drop`, destructure `Self` directly; if
        `Self` implements `Drop` and extracts a pointer/box field, store
        `Option<Box<T>>` / `Option<Pin<Box<T>>>` (zero size overhead via niche)
        and call `.take()`.

## 4. Safe `std` Primitives, Pure-Rust Logic & Scope Hygiene

-   **Use safe `std` pointer APIs when available**:
    -   `Box::into_non_null(b)` (stable in Rust 1.99+) instead of
        `unsafe { NonNull::new_unchecked(Box::into_raw(b)) }`.
    -   `NonNull::as_ptr()` instead of `unsafe { NonNull::as_ref() }` just to
        obtain a raw pointer (avoids creating an intermediate reference).
    -   `core::ptr::slice_from_raw_parts_mut(ptr, len)` instead of
        `unsafe { slice::from_raw_parts_mut(ptr, len) }` when constructing a
        `*mut [T]` for `Box::from_raw`.
    -   `tail.cast::<u8>().addr().checked_sub(base.as_ptr().addr())` +
        `slice.get(offset..)` instead of `unsafe { tail.offset_from(base) }`
        when checking whether an FFI pointer falls inside a slice.
    -   `ptr.wrapping_add(n)` / `ptr.wrapping_byte_add(n)` for cold address
        arithmetic, logging/comparison, or `mmap`/MMIO offsets outside a single
        Rust allocated object. Note that `wrapping_add` is not strictly better
        than `ptr::add`: `ptr::add` emits LLVM `inbounds` metadata that can
        enable optimizations in profiled hot loops, and neither removes the
        bounds/alignment/liveness proof required when dereferencing.
    -   `Box::leak(slice)` (rooted in a `static` if leak-checked) instead of
        `slice::from_raw_parts` to create permanently leaked `'static` test
        buffers—do **not** use `Box::leak` if you later reconstruct `Box` with
        `Box::from_raw`.
    -   `UnsafeCell::get_mut()` when you already hold `&mut UnsafeCell<T>`,
        instead of `unsafe { &mut *cell.get() }` or `as_mut_unchecked()`.
    -   `zeroize::Zeroize` instead of hand-rolled `ptr::write_volatile` +
        `compiler_fence` memory-scrubbing loops (note that `Vec::zeroize` also
        zeroes spare capacity, not just initialized `len`—stronger scrubbing,
        not identical codegen).
-   **Keep pure computation in safe Rust.** Do not cross FFI for simple string
    splitting, ASCII/UTF-8 counting, hex/base64 encoding (`hex`/`base64`
    crates), `HashSet` deduplication, or stateless checksums.
-   **Skip unprofiled micro-optimizations and pointer tricks.** Use safe slice
    indexing (`slice.first()`, `slice.last()`, `slice.get(..)`, `split_first`,
    `split_first_chunk`), `str::to_ascii_uppercase` (instead of
    `from_utf8_unchecked`), `JFloatArray::get_region` (instead of JNI
    `get_elements_critical`), safe `unreachable!()` / `.expect(...)` (instead of
    `std::hint::unreachable_unchecked()` / `unwrap_unchecked()` on cold paths,
    locked paths, or wildcards `_ =>` over foreign enums received as integers or
    open newtypes—note that if a foreign value is already a closed Rust `enum`,
    an unknown discriminant is UB *before* the `match`, so receive an integer or
    open newtype at FFI instead; also note that across async combinators,
    atomics, or helpers containing error-logging paths that block inlining
    unless outlined into `#[cold] #[inline(never)]`, LLVM often retains
    `unreachable!()` panic stubs or bounds checks, so check optimized
    disassembly before claiming zero codegen delta on a hot path), safe tuple keys (instead of raw-pointer
    bit-packing), by-value proxy structs `Field<'a>(&'a Row, usize)` (instead of
    DST fat-pointer punning just to implement `Index`), and two-phase APIs
    (e.g., `poll_advance` + `current`) instead of casting `&mut Self` through
    `ptr::from_mut` to work around borrow-checker NLL limits.
-   **Factor unavoidable `unsafe` into invariant-bearing structs and localize
    proofs.**
    -   Wrap only the exact unsafe operation—prefer multiple small `unsafe`
        blocks over one large block, and never wrap surrounding assertions, null
        checks, or whole closures.
    -   When code relies on non-local properties, encapsulate the `unsafe` in a
        small struct with private fields and a documented struct-level safety
        invariant (`// Safety invariant: ...`), and uphold that invariant at
        every constructor and mutator.
    -   **Anti-pattern — cosmetic `unsafe` removal via direct construction:**
        Do **not** replace calls to an `unsafe fn` invariant-checking
        constructor (such as `unsafe { Self::new_unchecked(p) }`,
        `Self::from_raw(p)`, or a private `unsafe fn new()`) with direct
        `Self(p)` / `Self { ... }` struct-literal construction inside the same
        module just to lower the `unsafe` keyword count (and likewise do not
        drop `unsafe` from a private helper by moving its exact unchecked
        preconditions into a plain comment, or merge unrelated `unsafe` blocks
        just to cut block count). The same safety invariant still spans the
        module's privacy boundary; bypassing the `unsafe fn` funnel only removes
        the compiler-enforced `unsafe` marker and `// SAFETY:` site check,
        making documentation and auditability worse. Keep the `unsafe fn` funnel
        (or place the type in a tight submodule whose sole entry point is that
        constructor).
    -   If many `unsafe` sites in a file repeat the same preconditions, first
        extract a shared helper or wrapper struct. Where repetition truly
        remains, write one complete per-file/module comment documenting the
        shared invariant and cite it from each `// SAFETY:` comment alongside
        any call-site-specific conditions—never use repetition as an excuse for
        terse or incomplete proofs. Every newly introduced or refactored
        `unsafe fn` (even private) and `unsafe extern "C"` boundary must carry a
        complete, self-contained `# Safety` section (without relying on links to
        private internals), and any claimed foreign-header contract must be
        verified against the actual header rather than copied from an existing
        comment.

## 5. Concurrency, `Send`/`Sync`, Shared Memory & `Pin`

-   **Do not write redundant or unsound `unsafe impl Send` / `Sync`.** Omit
    manual impls when all fields already auto-derive them (use
    `PhantomData<fn() -> T>` when an unused type parameter suppresses
    auto-traits). Never wrap `&T` (where `T: !Sync`) in a `Send` raw-pointer
    newtype to make an async future `Send`—take `&mut self` (since `&mut T:
    Send` when `T: Send`), add `Mutex`/`RwLock`, or drop `+ Send`. Never mark
    single-waiter handles `Sync`; take `self` by value or `&mut self` instead.
-   **Use atomics for shared RAM, volatile only for MMIO.** Replace
    `static mut` with `Atomic*`, `OnceLock`, or `LazyLock`. For lock-free
    shared-memory buffers (such as seqlocks), model headers and payloads with
    `AtomicU64`/`AtomicU32`/`&[AtomicU8]` instead of `read_volatile` /
    `write_volatile` on non-atomic pointers: use **uniform atomic width** on
    overlapping bytes (never mix `AtomicU8` and `AtomicU64`) and proper
    `Acquire`/`Release` ordering on sequence counters. Reserve `read_volatile`
    and `write_volatile` for **MMIO hardware registers** with side effects.
-   **Avoid manual `Pin` projection and raw-pointer interior mutability.**
    Accept `Pin<&mut T>` directly rather than calling `Pin::new_unchecked`, use
    `pin-project` (`#[pin]` + `#[pinned_drop]`) or `pin-project-lite` (`#[pin]`
    + `impl PinnedDrop` inside `pin_project!`) for structural field projection
    instead of `map_unchecked_mut` or `Pin::into_inner_unchecked`, use safe
    `Pin::as_ref().get_ref()` or `Pin::into_ref(self).get_ref()` when only
    `&Self` is needed, use safe `Pin::set` to replace `Unpin` values, do not
    assume `!Sized` prevents moving out of `&mut T`, and never fabricate
    `&mut *self.raw` under `&self` on a `Sync` type.
-   **Prefer safe types over `unsafe trait`.** Model compile-time/runtime
    capabilities (such as CPU feature tokens) as zero-sized witness structs
    with a private `()` field and a safe trait, separate key indirection into
    a safe trait rather than aliasing keys on `Option<T>` or `dyn Trait`, and
    add `PhantomData<&'a _>` lifetimes to handles instead of governing `'static`
    handles with an `unsafe trait`.

## 6. Process-Global Environment Mutation

In Rust 2024, `std::env::set_var` and `std::env::remove_var` are `unsafe`
because concurrent `getenv` calls in other threads (including C/C++ runtime
threads) cause UB.

-   **Production code**: Store runtime configuration in an in-memory options
    struct initialized once from `std::env::var`, rather than writing config
    back into the process environment.
-   **Unit tests**: Inject configuration explicitly via function parameters, an
    options struct, or an env-lookup closure (`impl Fn(&str) -> Option<String>`).
    When testing real environment-variable handling end-to-end, spawn a child
    process with `std::process::Command::env` / `env_remove`.

## References

-   The Rust Reference — Behavior considered undefined:
    `https://doc.rust-lang.org/reference/behavior-considered-undefined.html`
-   The Rustonomicon: `https://doc.rust-lang.org/nomicon/`
-   `zerocopy` crate docs: `https://docs.rs/zerocopy`
-   `rustix` crate docs: `https://docs.rs/rustix`
