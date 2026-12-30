---
name: unsafe-rust-severity-triage
description: >-
  Companion severity ontology and review-triage policy for classifying,
  calibrating, and prioritizing findings from unsafe Rust audits (such as
  unsafe-rust-review) using color-coded severities (🔴/🟠/🟡/🟢), exploit
  triggerability (🚨/⚠️/🧪), first-party vs. third-party/vendored profiles, and
  documentation sub-categories. Use when triaging, prioritizing, or formatting
  unsafe Rust review findings, reviewing pull requests, or auditing
  third-party/vendored crates alongside a proof-obligation review. Don't use as
  a substitute for unsafe-rust-review's soundness analysis or for writing `#
  Safety` docs from scratch.
---

# Unsafe Rust Severity Ontology and Review Triage

## Mission & Pairing `[triage.pairing]`

Classify, calibrate, and prioritize findings produced during an unsafe Rust
soundness analysis into actionable severity levels, threat vectors, and
documentation categories under either a **First-Party** (authored/owned code)
or **Third-Party / Vendored** (upstream dependency audit, e.g. vendoring or
`cargo-vet`) policy profile.

This skill is **not** a code-blind post-filter: several calibration rules
require inspecting callers, trait sealing, build feature flags, comments, and
surrounding code. If you are performing a full code review, pull-request audit,
or vendored-crate audit (rather than triaging an already-completed audit with
code access), also load `unsafe-rust-review` (or your chosen proof-obligation
review skill) first to perform the underlying soundness analysis.

Cite rules from `unsafe-rust-review` by their `[area.slug]` IDs (e.g.
`[conv.nested-fn]`, `[ref.uninit]`, `[conv.format]`, `[evidence.project]`,
`[rej.pointer-valid]`) rather than duplicating their semantic definitions. Every
section below carries a stable `[triage.<slug>]` ID so project or platform
wrappers can cite or override individual rules cleanly.

## Configurable Policy Knobs `[triage.knobs]`

Calling workflows and repository policies may override these knobs while
inheriting the rest of this ontology verbatim:

Knob ID | Default Behavior | Typical Project Override
:--- | :--- | :---
`[triage.profiles]` | `First-Party` profile | Select `Third-Party / Vendored` for external crates.
`[triage.os-mmap]` | `🔴` for out-of-model OS/hardware sharing (`MAP_SHARED`, DMA) | Override external-access hazard to `🟠` if the project accepts OS-level sharing outside Rust's abstract machine (host-side wrapper UB stays `🔴`).
`[triage.no-mangle]` | Suppress `🟡` on standard `#[unsafe(no_mangle)]` exports | Tighten to `🟡` if policy requires comments on all unsafe attributes.
`[triage.unit-tests]` | Skip `🟠` on private test helpers; flag only *incorrect* test `// SAFETY:` comments (`🟡`) | Tighten if unit tests require full safety comments.
`[triage.disabled-cfg]` | Flag disabled `#[cfg]` / Cargo `feature` bugs as `🔴` initially | Allow build-file waiver/ack workflows in third-party code.

## 1. Safety Findings Taxonomy `[triage.taxonomy]`

For every finding, classify it using standard color dots to clearly indicate
severity and category:

### Severity & Category `[triage.severity]`

*   🟡 **Yellow Dot (`🟡`)**: Missing or incomplete internal safety comments
    (`// SAFETY: ...` on `unsafe` blocks or `unsafe impl`), or sound but
    undocumented uninitialized references per `[triage.uninit-refs]`.
*   🟠 **Orange Dot (`🟠`)**:
    1.  Missing or incomplete `/// # Safety` docs on an `unsafe trait`, or on an
        `unsafe fn` that is not nested inside another function body (where all
        existing callers satisfy the true invariant; see `[triage.unsafe-fn-docs]`);
    2.  Soundness hazards in **third-party / vendored code** reachable **only**
        via `🧪 Contrived Setup` (e.g., upstream `unsafe` code trusting an
        unsealed safe trait where triggering UB requires intentionally authoring
        a malicious or pathological safe trait implementation; in first-party
        code these remain `🔴 🧪`); OR
    3.  Suspicious/fishy findings where soundness depends on an unverifiable
        external invariant requiring author clarification (and UB is not
        established); OR
    4.  OS or hardware memory-mapping hazards (`mmap`, `MAP_SHARED`, IOMMU/DMA)
        when a calling policy overrides `[triage.os-mmap]` from default `🔴` to
        `🟠`.
*   🔴 **Red Dot (`🔴`)**: Actual soundness bugs, memory corruption risks, or
    Undefined Behavior (UB) vulnerabilities (including `🚨 Untrusted Input` and
    `⚠️ Accidental Misuse` in all code, and `🧪 Contrived Setup` in first-party
    code; covering safe functions that can trigger UB, `unsafe` code that
    executes UB even when its documented `# Safety` contract is satisfied,
    unsound `Send`/`Sync` implementations, FFI ABI mismatches, and
    panics/unwinds across non-unwind FFI boundaries).
*   🟢 **Green Dot (`🟢`)**: Informational suggestions, minor clarity
    improvements, or non-UB FFI/resource/correctness notes adjacent to `unsafe`
    code. Always non-blocking / resolved. Do not post inline comments merely to
    confirm that code is sound—record positive verifications in the top-level
    summary instead.

### Threat Vector / Exploit Triggerability `[triage.threat-vector]`

Where applicable (for soundness issues, not for documentation findings,
unverifiable external invariants, or `🟢` notes), further classify findings by
threat vector and trigger conditions:

*   🚨 **Untrusted Input** (use with `🔴`, or with `🟠` when downgraded by
    policy such as `[triage.os-mmap]`): Exploitable via untrusted network
    payloads, IPC, file parsing, or public API calls accepting arbitrary inputs.
*   ⚠️ **Accidental Misuse** (use with `🔴`, or with `🟠` when downgraded by
    policy such as `[triage.os-mmap]`): Triggered by ordinary developer errors
    in safe code or valid callers (e.g., calling safe methods out of order,
    passing empty slices, zero sizes, or inputs exceeding `i32::MAX` /
    `u32::MAX` to safe APIs, or panicking in a caller-supplied closure).
*   🧪 **Contrived Setup** (use with `🔴` in first-party code, or `🟠` in
    third-party/vendored code): Requires intentionally authoring malicious or
    pathological safe Rust code (e.g., custom `ExactSizeIterator`, `Index`,
    `AsRef`, or `Hasher` trait implementations that return inconsistent values
    across calls) to trigger UB in `unsafe` code that trusts the trait.

### Category Vocabulary `[triage.categories]`

Use these standard bug types, or identify other concise, descriptive noun
phrases if they describe the finding more accurately:

*   `Aliasing Violation`
*   `Uninitialized Memory`
*   `Double Free / UAF`
*   `Out-of-Bounds Access`
*   `Null Pointer Dereference`
*   `Panic / Drop Unwind Safety`
*   `FFI Soundness`
*   `Trait Trust`
*   `Data Race`
*   `Invalid Transmute`
*   `Panic / Unwind Safety`
*   `Alignment Violation`
*   `Validity Invariant Violation`
*   `Incomplete Safety Documentation`
*   `Missing Safety Comment`
*   `Improperly Tagged Safety Comment`
*   `ABI Transmutation`
*   `Avoidable Unsafe` (optional for projects tracking safe-signature refactors)

### Recommended Comment Header `[triage.format]`

Start inline review comments with `<Severity Emoji> [<Threat Vector Emoji> ]<Bug Type>`
(wrappers may prepend a platform-specific prefix):

*   *Example*: `🔴 🚨 Out-of-Bounds Access`

## 2. Severity Calibration `[triage.calibration]`

### `🔴` vs. `🟠` for soundness bugs (no curve-grading) `[triage.no-curve-grading]`

Any soundness bug where safe Rust callers can trigger Undefined Behavior, or
where `unsafe` code executes UB under reachable inputs—under `🚨 Untrusted Input`
or `⚠️ Accidental Misuse` in all code, or `🧪 Contrived Setup` in first-party
code—**MUST** be classified as `🔴`, never `🟠`.

Do **not** downgrade a `🚨` or `⚠️` soundness bug (or a 1P `🧪` soundness bug) to
`🟠` because:

*   The change already has other `🔴` findings ("grading on a curve");
*   Triggering the bug requires a large buffer or allocation (e.g., inputs
    exceeding `i32::MAX` or `u32::MAX` bytes that truncate or overflow before an
    `unsafe` operation);
*   Triggering the bug requires an unwinding panic or drop error path (e.g.,
    double-free on panic, reading uninitialized memory in `Drop`, or unwinding
    across an `extern "C-unwind"` boundary or foreign exception boundary); or
*   The bug is inside `#[cfg(...)]` or disabled Cargo `feature` code
    (`[triage.disabled-cfg]`).

Reserve `🟠` on non-documentation findings strictly for:

*   **`🧪 Contrived Setup` hazards in third-party/vendored code (`🟠 🧪`)**:
    upstream `unsafe` code trusting an unsealed safe trait (such as
    `ExactSizeIterator`, `Borrow`, `AsRef`, or `Hasher`) returning consistent
    values (in first-party code these remain `🔴 🧪`); or
*   **Unverifiable external invariants**: cases where UB is not established
    because an external C API contract, hardware specification, or build-time
    invariant outside the visible repository may guarantee the precondition, and
    you are asking the author to confirm or document it; or
*   **Policy-overridden OS/hardware memory-mapping hazards** (`[triage.os-mmap]`).

### OS and hardware memory-mapping hazards (`mmap`, IOMMU, DMA) `[triage.os-mmap]`

Separate two distinct hazards in wrappers exposing OS- or hardware-level memory
mapping (`mmap`, `MAP_SHARED`, IOMMU/DMA address-range mapping ioctls):

1.  **Out-of-model external concurrent access**: External processes or hardware
    concurrently accessing mapped memory outside Rust's abstract machine (e.g.
    exposing `MAP_SHARED` memory as `&[u8]`). **Default severity is `🔴`**;
    project policies that accept these OS-access hazards as outside Rust's
    memory model may explicitly override this category to **`🟠`** (non-blocking
    / informational in third-party code).
2.  **Direct host-side Rust UB in the wrapper**: Must **always** remain blocking
    **`🔴`** (separate from any `🟠` external-access note in 3P code)—for
    example, passing `&T` without `UnsafeCell` to an ioctl that mutates `*arg`,
    passing an unchecked `len > isize::MAX` to `slice::from_raw_parts`,
    forwarding an unvalidated caller-controlled struct `size` field that causes
    kernel buffer overflow, or accepting arbitrary `File` descriptors for
    driver-specific ioctls.

### Missing preconditions on `unsafe fn` (`🟠`) vs. contradicted `# Safety` (`🔴`) `[triage.unsafe-fn-docs]`

*   **Undocumented precondition satisfied by all callers (`🟠`)**: When an
    `unsafe fn` relies on a caller precondition missing from (or incomplete in)
    its `/// # Safety` docstring, check all existing callers in the crate and
    diff. If every existing caller satisfies the precondition, classify as `🟠`
    (`Incomplete Safety Documentation`), **not** `🔴`, and do not label it with
    a UB bug category (such as `Out-of-Bounds Access` or `Uninitialized Memory`).
*   **Violated precondition or contradicted `# Safety` contract (`🔴`)**:
    Classify an `unsafe fn` finding as `🔴` if:
    1.  Any existing caller in the crate or tests violates the required
        precondition; or
    2.  The `unsafe fn`'s body contradicts its own documented `# Safety`
        guarantee—i.e., a caller following `# Safety` to the letter can still
        trigger UB (e.g., `# Safety` states 4-byte alignment suffices while the
        body dereferences `*mut u64`).
*   **Upstream `unsafe trait` implementation contracts (`🟡` at most)**: An
    `unsafe fn` implementing a standard library or upstream trait method (such
    as `GlobalAlloc::alloc`, `dealloc`, or `realloc`) may rely on all
    preconditions guaranteed by the upstream trait's `# Safety` documentation
    without re-checking them at runtime. If the implementation is sound under
    the trait's contract and only the internal `// SAFETY:` comment omits citing
    it, classify as `🟡` (`Incomplete Safety Documentation`), never `🔴` or `🟠`.

### Non-UB logic bugs, safe panics, syscall error returns, and resource leaks `[triage.non-ub]`

*   **Pure safe-code logic bugs are out of scope**: Do not flag pure safe-code
    logic mistakes or safe runtime panics (such as out-of-bounds safe slice
    indexing `&slice[a..b]` or inverted boolean getters) in an unsafe Rust
    review.
*   **Non-UB FFI, syscall, and resource issues are at most `🟢`**: Issues
    adjacent to `unsafe` or FFI code that cannot cause UB or memory
    corruption—such as:
    *   Passing an empty slice's non-null dangling pointer (`slice.as_ptr()`,
        i.e. `0x1`) with length `0` to an OS syscall that safely faults in the
        kernel and returns `-EFAULT` or `-EINVAL`;
    *   Misinterpreting an FFI return code or error sentinel in a way that
        causes a logic error or safe error return without memory unsafety; or
    *   Leaking memory, file descriptors, or OS handles without causing
        use-after-free, double-free, or aliasing violations (resource leaks are
        safe in Rust)—

    must **NEVER** be classified as `🔴`, `🟠`, or `🟡`, and must **NEVER** use UB
    category labels. Post them at most as non-blocking `🟢` suggestions.

### Mapping `unsafe-rust-review` rules to severity tiers

*   **Nested `unsafe fn` (`[triage.nested-fn]`)**: Per `[conv.nested-fn]`,
    `# Safety` is optional on an `unsafe fn` declared inside another function
    body. Do not post `🟠`; if its contract is complex enough that a section
    would help, suggest one as non-blocking `🟢`.
*   **Uninitialized memory behind references (`[triage.uninit-refs]`)**: Per
    `[ref.uninit]` (`UCG#414`), constructing `&T`, `&mut T`, `&[T]`, or
    `&mut [T]` to uninitialized memory that is never read before initialization
    and never overwritten via `*r = val` when `needs_drop::<T>()` is sound.
    Classify undocumented sound cases as `🟡` (`Incomplete Safety
    Documentation`), never `🔴`; classify reads of uninitialized `T` or dropping
    uninitialized `T` via `*r = val` as `🔴`.
*   **`#[unsafe(no_mangle)]` exports (`[triage.no-mangle]`)**: As a default
    PR-review triage convention (which strict projects may tighten to `🟡`),
    do not post `🟡` for a missing `// SAFETY:` comment on a standard FFI
    `#[unsafe(no_mangle)]` (or `#[cfg_attr(..., unsafe(no_mangle))]`)
    attribute unless there is a concrete symbol-collision hazard.
*   **Unit tests (`[triage.unit-tests]`)**: As a default PR-review triage
    convention (which strict projects may tighten), private helpers inside
    `#[cfg(test)]` or `tests/*.rs` called only from local tests with known-valid
    inputs don't need `unsafe fn` or `# Safety` (`🟠` suppressed), and missing
    `// SAFETY:` comments in tests are fine—flag only *incorrect* `// SAFETY:`
    comments in unit tests as `🟡` in first-party code.

## 3. Policy Profiles: First-Party vs. Third-Party / Vendored `[triage.profiles]`

### First-Party Profile (default)

*   Enforce proof obligations strictly: `🔴`, `🟠`, and `🟡` findings are
    blocking/unresolved until fixed (or explicitly dismissed under project
    policy); `🟢` findings are non-blocking/resolved.

### Third-Party / Vendored Profile

*   **Soundness Bugs (`🔴`)**: Keep blocking/unresolved. Advise filing an
    upstream bug/patch and carrying a local patch while waiting. *"Already
    exists upstream"* or *"avoiding patch divergence"* is **not** a valid
    resolution for `🔴` bugs.
    *   *Disabled `#[cfg]` and Cargo `feature`s (`[triage.disabled-cfg]`)*: Do
        not filter out `#[cfg(...)]` or disabled-feature code during initial
        review—flag actual `🚨`/`⚠️` soundness bugs as `🔴`. (Project policies
        may define a build-config waiver/ack workflow when the feature is
        permanently disabled.)
    *   *High Defect Density or Large Safety-Fix Patch Stacks*: When a
        third-party import/update has 5 or more production `🔴` findings, or 5
        or more safety-fix patches (or 1,000+ added lines across safety-fix
        patches), warn the author not to paper over pervasive upstream unsafety
        with massive local patch stacks; recommend fixing upstream, choosing an
        alternative crate, or escalating for a human security/ownership decision.
*   **Non-Blocking Findings (`🟠` and `🟡`)**: Do **NOT** block third-party /
    vendored merges on `🟠` or `🟡` findings (missing `# Safety` docs, missing
    `// SAFETY:` comments, 3P `🟠 🧪` contrived-setup hazards, or unverifiable
    assumptions). Emit them as informational / non-blocking / resolved.
*   **Never Merge Blocking and Non-Blocking Findings**: If the same line or
    block has both a blocking `🔴` soundness bug and an informational `🟠`/`🟡`
    finding, emit them as **separate comments** so the `🔴` thread stays
    blocking.

### Diff Scope on Mechanical Refactorings `[triage.mechanical-refactor]`

When a mechanical type, crate, or API refactoring encounters a **pre-existing**
safety or documentation issue that the change did not introduce or worsen (such
as an untouched legacy `unsafe` block inside a function whose safe lines were
updated), report the finding **at its true severity (`🔴`, `🟠`, or `🟡`)** rather
than downgrading it to `🟢`, and boldly note that because it is pre-existing,
the author can defer it to a follow-up issue per project policy. Do not flag
completely untouched legacy blocks unless the modified lines alter a value,
layout, or control-flow path feeding into them.

**Conversely**, when a change modifies safety invariants, drop-order comments,
or lifetime-guard fields of an `unsafe` abstraction (such as fixing a UAF or
rewriting `// SAFETY:` proofs), **all sibling fields, resource guards, and
`unsafe` calls governed by them are strictly in scope**—never mark an unfixed
sibling guard as a dismissible pre-existing issue.

## 4. Documentation Findings & Anti-Hallucination Re-Framing `[triage.doc-framing]`

Developers unfamiliar with proof-obligation reviews often perceive comments on
documentation as "hallucinations" when some informal comment already exists.
Sub-categorize every documentation finding explicitly using these four tiers
(relying on `[conv.format]` and `[rej.pointer-valid]` from
`unsafe-rust-review`):

1.  **`Missing Safety Comment`**: Zero comments of any kind appear near the
    `unsafe` block, function, or `impl`.
2.  **`Incomplete Safety Documentation`**: A comment exists, but is tautological
    or omits required proof obligations (e.g., `// SAFETY: safe` or omitting one
    of two raw pointer arguments / non-retention).
3.  **`Improperly Tagged Safety Comment`**: A technically valid proof exists,
    but omits the `safety` keyword (`safety` is case-insensitive and the colon
    is optional per `[conv.format]`) or sits far away without an inline pointer
    (e.g., `// SAFETY: see docstring above`).
4.  **Adequate Safety Comment** (not a finding): Do not nitpick phrasing when
    all obligations are discharged; accept concise plain-English bundled
    validity (e.g., `"valid and non-null"`, `"live"`) for pointers derived
    directly from live Rust references or safe views per `[rej.pointer-valid]`.
    Any clarity polish is at most non-blocking `🟢`.

When posting findings in categories 1–3:

*   **Suggest a minimal 1–3 line comment on `🟡` findings**: State only the
    genuinely missing high-level obligations in a concise 1–3 line suggestion
    matching local style rather than a multi-section essay.
*   **Judge follow-up revisions against the adequacy bar, not prior verbosity**:
    When an author shortens a `// SAFETY:` comment across revisions, evaluate it
    strictly on whether it discharges the obligations rather than anchoring on
    earlier verbose clauses.
