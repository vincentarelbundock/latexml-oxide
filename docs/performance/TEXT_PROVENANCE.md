# Text provenance

Enable `text-provenance` on the `latexml` crate. It includes `token-locators`. No
`--source-map` switch is needed. The ordinary HTML transform runs without annotations.

## Try it

```sh
cargo run -p latexml --example text_provenance --features text-provenance -- latexml_oxide/tests/text_provenance/opening.tex
```

The example writes `output.html`, stylesheet resources and `provenance.json` in the working
directory. The first paragraph of this example comes from a macro definition. Its
words and its spaces are part of the same run. The invocation points to the
control sequence on line 4. The second paragraph has literal origins.

## Rust API and JSON

Wrap one synchronous conversion on the engine thread in
`latexml_core::text_provenance::capture(|| ...)`. It returns the closure's result and
a `Table`. Query `table.runs(&node)` with a live XML text node from that document.
An empty vector means the node was not tracked. The table is a snapshot of insertion
events. Query before mutating or dropping the document.

For HTML, wrap both stages together in `latexml_post::text_provenance::capture(|| ...)`.
Use `Converter::convert_content_to_native_document` and
`run_post_processing_native_logged` as in the example. A serialize/reparse boundary or
a switch to a worker thread breaks the association. The result pairs the closure's return
value with a vector of `HtmlText` records. Use one unsplit, whole-document transform per
capture. The JSON array mirrors these records.

- `root` selects the HTML head or body. `path` indexes **all** child nodes from that
  anchor, zero based, including whitespace and comments. The document-level whitespace
  that HTML parsers discard or relocate is omitted.
- `text` is the decoded result text. Each run covers a half-open interval
  `[start, end)` in **UTF-8 bytes of this text**, before entity escaping.
- `source` and `invocation` are optional. Each range identifies a file, a one-based
  line, and one-based Unicode scalar columns with an exclusive end. Resolve the
  interned `file` with `latexml_core::common::arena::to_string` on the conversion
  thread before its next engine reset. The JSON contains the resolved file name.
- `Literal`, `MacroDefinition` and `MacroArgument` distinguish direct spelling,
  replacement text and substituted parameters. Definition context survives forwarding.
  `invocation` denotes a control token when available, excluding its arguments.
  Group overlapping ranges by file and line to find repeated origins, even across nodes.
  An invocation can have multiple outputs and one source can have multiple invocations.
- `Transformed` includes case changes and ligatures. A retained range here gives
  context only. `Generated` includes synthesized tokens and output supplied without
  tracked text by post-processing. `Unknown` indicates missing or conflicting evidence.

A consumer can validate each record against a parsed document before using its offsets.

```js
const anchor = row.root === 'body' ? document.body : document.head
const node = row.path.reduce((parent, i) => parent?.childNodes[i], anchor)
if (node?.nodeType !== Node.TEXT_NODE || node.data !== row.text) return
```

HTML tree repair, script changes and fragment extraction can invalidate paths. Discard a
failed association. Do not relocate it by searching for similar prose. The map records
origin, not every dependency on a token or every effect of changing it.

## How it works and limits

The mouth records lexical ends beside existing token starts. Substitution creates
occurrence-specific handles for replacement and argument tokens, keeping one invocation
rather than an expansion tree. The document records runs on insertion, coalesces compatible
neighbours and checks final node content. Trailing whitespace removal clips the final runs.
Ligatures invalidate the affected node. An unchanged text copy into MathML `mtext` can
carry runs through the intermediate representation. Rebuilt math operators, complex boxes,
foreign bindings, copied subtrees and other post-processing may lose origin information.

For the bundled HTML stylesheets a second transform runs on a deep copy with delimited
run IDs. The observer compares child lists, attributes and decoded text against the real
result. A disagreement discards affected associations. Source text containing U+E000 or
U+E001 disables this pass, as do unsupported stylesheets. Only the original transform is
serialized. The extra tree and transform have a measurable cost. This is a conservative
subset for source synchronization, not a full trace of arbitrary TeX or XSLT execution.

## Native measurement

This experiment compares the same example and native handoff on upstream base
`e9ac3652a` (673 commits after `b954c9e5`). The base already has token starts,
fill-only inheritance, field tracking and resident post-processing. None ties
general emitted text to expansion roles. No prior editor adapter is required.

On Linux x86-64 with Rust 1.100.1 and shared prebuilt TeX Live 2025 format dumps,
build the example three times, saving each executable before the next build.

```sh
export CARGO_PROFILE_BENCH_OPT_LEVEL=1 CARGO_PROFILE_BENCH_LTO=false
export CARGO_PROFILE_BENCH_DEBUG=0 CARGO_PROFILE_BENCH_CODEGEN_UNITS=64
cargo build --profile bench -p latexml --example text_provenance
cargo build --profile bench -p latexml --example text_provenance --features token-locators
cargo build --profile bench -p latexml --example text_provenance --features text-provenance
```

Each row below uses three fresh processes per build, rotating build order. The columns
report medians in default / token-locators / text-provenance order. Wall time includes
engine initialization, input, compilation, post-processing and HTML serialization,
ending before JSON construction and output writes. Process CPU includes those writes.
Peak RSS (VmHWM) and retained RSS (VmRSS) were identical at the measurement point
after conversion with outputs live. They measure the process, including allocator
retention, and exclude subsequent JSON encoding. Runs and pretty JSON bytes are for
the provenance build only. File name lengths affect JSON size.

| Input | Wall ms | CPU ms | Peak and retained KiB | Runs | JSON bytes |
|---|---|---|---|---:|---:|
| Basic | 846 / 796 / 799 | 853 / 802 / 805 | 103384 / 103452 / 106360 | 58 | 18671 |
| Discontinuities | 1483 / 1466 / 1450 | 1487 / 1471 / 1457 | 107612 / 107412 / 110232 | 57 | 18715 |
| References | 780 / 795 / 813 | 788 / 799 / 821 | 105652 / 105760 / 108880 | 45 | 12947 |
| Opening | 782 / 795 / 784 | 788 / 801 / 793 | 103352 / 103616 / 106436 | 23 | 6643 |
| 200 formatted paragraphs | 849 / 852 / 862 | 856 / 855 / 972 | 107468 / 107768 / 111992 | 2815 | 1122135 |
| arXiv 2308.11202 | 8310 / 8166 / 8101 | 8207 / 8148 / 8102 | 135672 / 135880 / 160228 | 527 | 184156 |

The synthetic article repeated numbered paragraphs with italics, a definition,
a duplicated formatted argument, case conversion and accented text. The paper
was a local flattened input without its images. HTML contained missing-image
placeholders. All 54 outputs agreed byte for byte within each input. The paper's
wall ranges were 8141–10143 / 8095–8280 / 7982–8158 ms. Three overlapping
samples do not establish a speedup. The paper used 23.8 MiB more RSS than
token-locators. The synthetic sidecar was 18.6 times the HTML size, and encoding
it is a significant part of the extra CPU cost.

An independent parse5 6.0.1 check followed paths and compared exact source slices.
Of 21,181 body scalars on the paper (ASCII whitespace, script and style
excluded), 20,491 were exact (96.74%), 231 generated (1.09%), 354 transformed
(1.67%) and 105 unknown (0.50%). This measures DOM text, including generated
footer text, without a layout or editability test. Across all six inputs the checker
verified 2,583 paths and 2,174 exact runs on the first repetition. A separate replay
of 21 adversarial inputs verified 623 paths and 94 exact runs with zero mismatches.
Spelling checks alone cannot verify expansion role. The six Rust tests check specific
origins, including a paragraph entirely supplied by a preamble macro.

Limitations include intermediate macros that can classify an unchanged portion of
a case-conversion argument as definition text, unsupported copied content counted
as generated, and dependence on the engine's decoded source coordinates. A line
rewritten by TeX caret notation loses exact mappings from the rewrite onward.
No WASM size was measured. The available Emscripten compiler used Rust 1.99
nightly, below the workspace's Rust 1.100 minimum.
