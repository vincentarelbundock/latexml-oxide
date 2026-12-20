#![cfg(feature = "text-provenance")]

#[path = "../examples/text_provenance.rs"]
mod demo;

use std::path::Path;

use latexml_core::{
  common::arena,
  text_provenance::OriginKind::{
    self, Generated, Literal, MacroArgument, MacroDefinition, Transformed,
  },
};
use latexml_post::text_provenance::HtmlText;

fn convert(fixture: &str) -> (String, Vec<HtmlText>) {
  latexml_core::init_thread_engine();
  demo::convert(
    &Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("tests/text_provenance")
      .join(fixture),
  )
}

fn occurrences<'a>(nodes: &'a [HtmlText], word: &'a str) -> Vec<(&'a HtmlText, usize)> {
  nodes
    .iter()
    .flat_map(|node| {
      node
        .text
        .match_indices(word)
        .map(move |(offset, _)| (node, offset))
    })
    .collect()
}

fn assert_source(
  (node, offset): (&HtmlText, usize),
  word: &str,
  origin: OriginKind,
  file: &str,
  line: u32,
  column: u32,
) {
  for (byte, _) in word.char_indices() {
    let output = offset + byte;
    let run = node
      .runs
      .iter()
      .find(|run| run.start <= output && output < run.end)
      .unwrap_or_else(|| panic!("Missing origin at {output} in {:?}", node.text));
    assert_eq!(run.origin, origin, "Wrong origin in {:?}", node.text);
    let source = run.source.as_ref().expect("Expected exact source");
    assert!(
      Path::new(&arena::to_string(source.file)).ends_with(file),
      "{:?}",
      source.file
    );
    assert_eq!(source.line, line);
    assert_eq!(
      source.start + node.text[run.start..output].chars().count() as u32,
      column + word[..byte].chars().count() as u32,
    );
    assert_eq!(
      source.end - source.start,
      node.text[run.start..run.end].chars().count() as u32
    );
  }
}

#[test]
fn literal_and_macro_origins_use_exact_source_coordinates() {
  let (html, nodes) = convert("basic.tex");
  assert!(html.contains("Hello world."));
  assert_source(
    occurrences(&nodes, "Hello world.")[0],
    "Hello world.",
    Literal,
    "basic.tex",
    3,
    1,
  );
  assert_source(
    occurrences(&nodes, "world")[1],
    "world",
    MacroArgument,
    "basic.tex",
    5,
    15,
  );

  let canada = occurrences(&nodes, "Canada");
  assert_eq!(canada.len(), 6);
  for (&occurrence, (origin, line, column)) in canada.iter().zip([
    (MacroDefinition, 7, 23),
    (MacroArgument, 11, 11),
    (MacroArgument, 14, 8),
    (MacroArgument, 14, 8),
    (MacroArgument, 15, 8),
    (MacroArgument, 15, 8),
  ]) {
    assert_source(occurrence, "Canada", origin, "basic.tex", line, column);
  }
  let (node, at) = canada[0];
  let run = node
    .runs
    .iter()
    .find(|run| run.start <= at && at < run.end)
    .unwrap();
  let invocation = run.invocation.as_ref().expect("Expected macro invocation");
  assert_eq!((invocation.line, invocation.start), (8, 1));
}

#[test]
fn generated_and_transformed_text_do_not_claim_exact_source() {
  let (_, nodes) = convert("basic.tex");
  let (node, at) = occurrences(&nodes, "HELLO")[0];
  let run = node
    .runs
    .iter()
    .find(|run| run.start <= at && at < run.end)
    .unwrap();
  assert_eq!(run.origin, Transformed);

  assert!(nodes.iter().flat_map(|node| &node.runs).any(|run| {
    run.origin == Generated
      && run.source.is_none()
      && run
        .invocation
        .as_ref()
        .is_some_and(|range| range.line == 17)
  }));
}

#[test]
fn discontinuities_keep_file_line_and_structural_context() {
  let (_, nodes) = convert("discontinuities.tex");
  for (word, file, line, column) in [
    ("Hello", "discontinuities.tex", 7, 1),
    ("world", "discontinuities.tex", 8, 2),
    ("Chapter text.", "chapter.tex", 1, 1),
    ("café", "discontinuities.tex", 16, 10),
    ("😀", "discontinuities.tex", 16, 23),
  ] {
    assert_source(
      occurrences(&nodes, word)[0],
      word,
      Literal,
      file,
      line,
      column,
    );
  }

  let paragraphs = occurrences(&nodes, "Same paragraph.");
  assert_eq!(paragraphs.len(), 2);
  assert_ne!(paragraphs[0].0.path, paragraphs[1].0.path);
  for (&occurrence, line) in paragraphs.iter().zip([12, 14]) {
    assert_source(
      occurrence,
      "Same paragraph.",
      Literal,
      "discontinuities.tex",
      line,
      1,
    );
  }

  let canada = occurrences(&nodes, "Canada");
  assert_eq!(canada.len(), 2);
  assert_ne!(canada[0].0.path, canada[1].0.path);
  for occurrence in canada {
    assert_source(
      occurrence,
      "Canada",
      MacroArgument,
      "discontinuities.tex",
      20,
      17,
    );
  }
  let phrase = "Defined before visible paragraphs";
  assert_source(
    occurrences(&nodes, phrase)[0],
    phrase,
    MacroDefinition,
    "discontinuities.tex",
    5,
    29,
  );

  let (math, offset) = occurrences(&nodes, "inner words")[0];
  assert_source(
    (math, offset),
    "inner words",
    MacroArgument,
    "discontinuities.tex",
    22,
    16,
  );
  assert_eq!(math.root, "body");
  let (variable, _) = occurrences(&nodes, "x")
    .into_iter()
    .find(|(n, _)| n.text == "x")
    .unwrap();
  assert_eq!(variable.runs[0].origin, OriginKind::Unknown);
  let (prose, _) = occurrences(&nodes, "Math:")[0];
  assert_ne!(math.path, prose.path);
}

#[test]
fn rendered_typography_only_claims_source_for_exact_text() {
  let (_, nodes) = convert("discontinuities.tex");
  for node in &nodes {
    for run in &node.runs {
      let Some(source) = &run.source else { continue };
      let input = if Path::new(&arena::to_string(source.file)).ends_with("chapter.tex") {
        include_str!("text_provenance/chapter.tex")
      } else {
        include_str!("text_provenance/discontinuities.tex")
      };
      let line = input.lines().nth(source.line as usize - 1).unwrap();
      let original: String = line
        .chars()
        .skip(source.start as usize - 1)
        .take((source.end - source.start) as usize)
        .collect();
      assert_eq!(&node.text[run.start..run.end], original);
    }
  }
}

#[test]
fn cross_references_and_citations_have_generated_text() {
  let (html, nodes) = convert("references.tex");
  assert!(html.contains("Reference:"));
  assert!(html.contains("Citation:"));
  let (paragraph_text, _) = occurrences(&nodes, "Reference:")[0];
  let paragraph = &paragraph_text.path[..paragraph_text.path.len() - 1];
  for label in ["41", "CitationMarker"] {
    let (node, offset) = occurrences(&nodes, label)
      .into_iter()
      .find(|(node, _)| node.path.starts_with(paragraph) && node.path != paragraph_text.path)
      .unwrap_or_else(|| panic!("Missing rendered label {label} in the reference paragraph"));
    for byte in offset..offset + label.len() {
      let run = node
        .runs
        .iter()
        .find(|run| run.start <= byte && byte < run.end)
        .unwrap();
      assert_eq!(run.origin, Generated);
      assert!(run.source.is_none());
      assert!(run.invocation.is_none());
    }
  }
}

#[test]
fn first_visible_paragraph_maps_to_its_macro_definition() {
  let (_, nodes) = convert("opening.tex");
  let opening = "The first expedition crossed the northern glacier.";
  let literal = "Unrelated observers recorded the afternoon temperature.";
  let occurrence = occurrences(&nodes, opening)[0];
  assert_source(occurrence, opening, MacroDefinition, "opening.tex", 2, 28);
  let (node, offset) = occurrence;
  for run in node
    .runs
    .iter()
    .filter(|run| run.start < offset + opening.len() && offset < run.end)
  {
    let invocation = run
      .invocation
      .as_ref()
      .expect("Expected opening macro invocation");
    assert!(Path::new(&arena::to_string(invocation.file)).ends_with("opening.tex"));
    assert_eq!(
      (invocation.line, invocation.start, invocation.end),
      (4, 1, 14)
    );
  }
  assert_source(
    occurrences(&nodes, literal)[0],
    literal,
    Literal,
    "opening.tex",
    6,
    1,
  );
}
