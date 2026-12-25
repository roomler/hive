//! What the field under a conversation is made of, in which the person writes to the session (B38,
//! `docs/concepts/cockpit.md`): the text while it is typed ([`text`]), and what became of the prompts that
//! were sent ([`prompts`]).

pub mod prompts;
pub mod text;
