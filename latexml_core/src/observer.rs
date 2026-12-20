//! Optional synchronous callbacks for one conversion on the current thread.
use std::cell::Cell;

use libxml::tree::{Document, Node};

use crate::{digested::Digested, token::Token, tokens::Tokens};

/// Nodes are live only during the callback. A copy key is private to the
/// observer and travels with an intermediate tree until it is materialized.
pub trait XmlObserver: Sync {
  fn append(&self, node: &Node, text: &str, object: Option<&Digested>);
  fn rewrite(&self, node: &Node);
  fn forget(&self, node: &Node);
  fn save_copy(&self, node: &Node, text: &str) -> Option<usize>;
  fn apply_copy(&self, node: &Node, key: usize);
}

/// Receives the unmodified output and the optional diagnostic transform.
pub type TransformResult = Box<dyn FnOnce(&Document, Option<Document>)>;

/// Observes the embedded stylesheet name (None for external stylesheets) and
/// input before transformation. Return an independent copy to transform it
/// with the same parameters after the original. Both callbacks run under
/// the stylesheet lock and must not reenter the post processor.
pub type TransformObserver = fn(Option<&str>, &Document) -> (Option<Document>, TransformResult);

/// Observers may update locations only. Token spelling, catcodes and order must be preserved.
pub struct Hooks {
  pub xml:        &'static dyn XmlObserver,
  pub xslt:       Option<TransformObserver>,
  /// The compiler cleared the token location arena.
  pub reset:      fn(),
  /// A lexical handle and exclusive scalar column from an unmodified input line.
  pub lexical:    fn(u32, u32),
  /// The original handle and its new inherited copy.
  pub inherit:    fn(u32, u32),
  /// Whether to expose this handle to the ordinary HTML source map.
  pub visible:    fn(u32) -> bool,
  /// Copied tokens, invocation handle and whether these came from an argument.
  pub substitute: fn(&mut [Token], u32, bool),
  /// Invocation handle and completed expansion after normal location inheritance.
  pub expanded:   fn(u32, &mut Tokens),
  /// Case conversion receives the replacement first, then the original token.
  pub transform:  fn(Token, Token) -> Token,
}

thread_local! {
  static ACTIVE: Cell<Option<&'static Hooks>> = const { Cell::new(None) };
}

/// Install callbacks on this thread until the closure returns or unwinds.
pub fn scoped<T>(hooks: &'static Hooks, f: impl FnOnce() -> T) -> T {
  struct Restore(Option<&'static Hooks>);
  impl Drop for Restore {
    fn drop(&mut self) { ACTIVE.set(self.0); }
  }
  let _restore = Restore(ACTIVE.replace(Some(hooks)));
  f()
}

#[inline]
pub fn current() -> Option<&'static Hooks> { ACTIVE.get() }

pub fn xml() -> Option<&'static dyn XmlObserver> { current().map(|hooks| hooks.xml) }
