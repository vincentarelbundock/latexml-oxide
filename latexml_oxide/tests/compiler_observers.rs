#![cfg(feature = "compiler-observers")]

use std::{cell::Cell, panic::catch_unwind};

use latexml_core::{
  digested::Digested,
  observer::{Hooks, XmlObserver, scoped},
  token::clear_token_origins,
};
use libxml::tree::Node;

struct Dummy;
impl XmlObserver for Dummy {
  fn append(&self, _: &Node, _: &str, _: Option<&Digested>) {}
  fn rewrite(&self, _: &Node) {}
  fn forget(&self, _: &Node) {}
  fn save_copy(&self, _: &Node, _: &str) -> Option<usize> { None }
  fn apply_copy(&self, _: &Node, _: usize) {}
}

thread_local! {
  static EVENTS: Cell<u32> = const { Cell::new(0) };
}

const OUTER: Hooks = Hooks {
  xml:        &Dummy,
  xslt:       None,
  reset:      || EVENTS.set(EVENTS.get() * 10 + 1),
  lexical:    |_, _| {},
  inherit:    |_, _| {},
  visible:    |_| true,
  substitute: |_, _, _| {},
  expanded:   |_, _| {},
  transform:  |token, _| token,
};
const INNER: Hooks = Hooks {
  reset: || EVENTS.set(EVENTS.get() * 10 + 2),
  ..OUTER
};

#[test]
fn token_callbacks_follow_scope_even_after_unwind() {
  scoped(&OUTER, || {
    clear_token_origins();
    scoped(&INNER, clear_token_origins);
    clear_token_origins();
    let result = catch_unwind(|| {
      scoped(&INNER, || {
        clear_token_origins();
        panic!("leave the nested observer");
      });
    });
    assert!(result.is_err());
    clear_token_origins();
  });
  clear_token_origins();
  assert_eq!(EVENTS.get(), 12121);
}
