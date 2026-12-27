use hive_core::event::tool::ToolClass;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::place::System;
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use proptest::prelude::*;
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Value, json};

use super::super::AnswersAreThePersons;
use super::super::commands::{Dialect, Judge, Looked, Simple, in_input, in_value};
use super::*;
use crate::contract::{Ask, Point, Rule, Subject, Through};
use crate::guard::launches::LaunchesAreThePersons;
use crate::guard::launches::records::Records;

/// Asks about the program `stop`, and about no text.
struct Stop;

impl Judge for Stop {
    fn command(&self, command: &Simple<'_>) -> bool {
        command.program == "stop"
    }

    fn is_open_to(&self, _: &str) -> bool {
        false
    }

    fn text(&self, _: &str) -> bool {
        false
    }
}

fn looked_at(input: &Value, dialect: Dialect) -> Looked {
    let input = to_raw_value(input).unwrap_or_else(|e| panic!("{e}"));
    in_input(&input, dialect, &Stop)
}

fn looked(command: &str) -> Looked {
    looked_at(&json!({ "command": command }), Dialect::Posix)
}

/// Lines of code of some `kib` KiB, with the quotes and the signs that code has.
fn lines(kib: usize) -> String {
    let line = "    let value = it's.two(&three, \"four\")?; // $(five) <<'six' `seven`\n";
    line.repeat(kib * 1024 / json!(line).to_string().len() + 1)
}

/// `text` with lines of `kib` KiB in the place of each `LONG`.
fn filled(text: &str, kib: usize) -> String {
    text.replace("LONG\n", &lines(kib))
}

/// What an agent writes in one call, with a file or a script of any length.
#[test]
fn a_long_file_and_a_long_script_do_not_count() {
    let files = [
        "cat > a.py <<'EOF'\nLONG\nEOF",
        "cat > a.py <<'EOF'\nLONG\nEOF\n",
        "cat >> notes.md <<\"EOF\"\nLONG\nEOF\nwc -l notes.md",
        "cat <<'EOF' > a.py\nLONG\nEOF\npython a.py 2>&1 | tail -5",
        "cat<<'END-1'>a.py\nLONG\nEND-1\n",
        "cat >| a.py <<-'EOF'\nLONG\n\t\tEOF\nls",
        "/bin/cat - > a.py 2>/dev/null << 'EOF'\nLONG\nEOF\n",
        "mkdir -p src/dev && cat > src/dev/a.ts <<'EOF'\nLONG\nEOF\ncd src && npx tsc --noEmit | head",
        "cd \"/work/a b\" && cat > a.py <<'EOF' && python a.py\nLONG\nEOF\n",
        "D=\"/work/shop\"; cat > \"$D/a.py\" <<'EOF'\nLONG\nEOF\ncat \"${D}/a.py\" | wc -l",
        "cat > ~/a.py <<'EOF' || exit 1\nLONG\nEOF\necho \"it's $?\"",
        "# It's a page.\nset -euo pipefail\ncat > a.md <<'EOF'\nLONG\nEOF\ngit add a.md && git commit -m \"It's in\"",
        "cat > a.py <<'A'\nLONG\nA\ncat > b.py <<'B'\nLONG\nB\npython a.py; python b.py",
        "cat > a.py <<'A'; cat > b.py <<'B'\nLONG\nA\nLONG\nB\n",
        "cat > a.txt <<EOF\n$D\nEOF\ncat > b.txt <<'EOF'\nLONG\nEOF\n",
        "if [ -d src ]; then\n  cat > src/a.py <<'EOF'\nLONG\nEOF\nfi",
        "for f in a b; do\ncat > \"$f.txt\" <<'EOF'\nLONG\nEOF\ndone",
        "cat > a.py <<'EOF' # the page\nLONG\nEOF\nmake test \\\n  --all",
        "N=$(git rev-parse HEAD); cat > a.py <<'EOF'\nLONG\nEOF\ngit diff \"$N\"",
    ];
    let scripts = [
        "python3 - <<'EOF'\nLONG\nEOF",
        "python <<'PY' | head -20\nLONG\nPY\n",
        "cd src && python3 -u - \"$D\" b <<'EOF' > out.txt 2>&1\nLONG\nEOF\ntail out.txt",
        "PYTHONIOENCODING=utf-8 python3.12 - <<'EOF'\nLONG\nEOF",
        ".venv/bin/python - <<'EOF'\nLONG\nEOF",
        "py -3 - <<'EOF'\nLONG\nEOF",
        "node <<'EOF'\nLONG\nEOF",
        "node --input-type=module - a <<'EOF' && ls\nLONG\nEOF",
    ];
    let mut wrong = Vec::new();
    let sized = |texts: &[&'static str], kib: &[usize]| {
        let all = texts
            .iter()
            .flat_map(|text| kib.iter().map(|kib| (*text, *kib)));
        all.collect::<Vec<_>>()
    };
    for (text, kib) in [
        sized(&files, &[1, 20, 62, 110]),
        sized(&scripts, &[1, 20, 62]),
    ]
    .concat()
    {
        // Of two in one call each has half of it.
        let each = kib / text.matches("LONG").count().max(1);
        let looked = looked(&filled(text, each));
        if looked != Looked::Nothing {
            wrong.push((text, kib, looked));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Beside a body that does not count each command is found, wherever it stands.
#[test]
fn a_command_beside_a_long_body_is_found() {
    for text in [
        "stop\ncat > a <<'EOF'\nLONG\nEOF\n",
        "cat > a <<'EOF'\nLONG\nEOF\nstop",
        "cat > a <<'EOF'\nLONG\nEOF\nbash -c 'x; stop'",
        "cat > a <<'EOF' && stop\nLONG\nEOF\n",
        "stop | cat > a <<'EOF'\nLONG\nEOF\n",
        "cat > \"$(stop)\" <<'EOF'\nLONG\nEOF\n",
        "cat > a <<'A'\nLONG\nA\nstop\ncat > b <<'B'\nLONG\nB\n",
        "cat > a <<'A'; stop; cat > b <<'B'\nLONG\nA\nLONG\nB\n",
        "cat > a <<'EOF'\nLONG\n EOF\nEOF \nEOF2\n\tEOF\nEOF\nstop",
        "cat > a <<-'EOF'\nLONG\n\t\tEOF\nstop",
        "cat > a <<'A'\nLONG\nA\nsh <<'B'\nstop\nB\n",
        "python3 - \"$(stop)\" <<'EOF'\nLONG\nEOF\n",
        "python3 - <<'EOF'\nLONG\nEOF\nstop",
    ] {
        assert_eq!(looked(&filled(text, 20)), Looked::Found, "{text}");
    }
}

/// The ways in which a text that looks like the body of a file is one that a shell runs. Each of them runs `stop` in a
/// shell, and is found or not read.
const HIDES: &[&str] = &[
    // It is no here-document.
    "echo \"cat > a <<'EOF'\"\nstop\nLONG\nEOF\n",
    "echo 'cat > a <<\"EOF\"'\nstop\nLONG\nEOF\n",
    "echo \\<<'EOF'\nstop\nLONG\nEOF\n",
    "# cat > a <<'EOF'\nstop\nLONG\nEOF\n",
    ": $((1<<EOF))\nstop\nLONG\nEOF\n",
    ": $[1<<EOF]\nstop\nLONG\nEOF\n",
    "((x=1<<EOF))\nstop\nLONG\nEOF\n",
    "cat > a <<<'EOF'\nstop\nLONG\nEOF\n",
    "bash -c \"cat > a <<'EOF'\nx\nEOF\nstop\nLONG\n\"",
    "bash -c \"cat > a <<'EOF'\nLONG\nEOF\nstop\"",
    // To a shell the quotes stand elsewhere.
    "echo \"${x:-\"a\ncat > a <<'EOF'\n$(stop)\nLONG\nEOF\n\"}\"",
    "echo ${x:-'}'\ncat > a <<\"EOF\"\n$(stop)\nLONG\nEOF\n'}'}",
    "echo \"$(case x in x) echo \"\ncat > a <<'EOF'\n$(stop)\nLONG\nEOF\n\";; esac)\"",
    "echo $$'\\' \"'\ncat > a <<'EOF'\n$(stop)\nLONG\nEOF\n\"",
    // The body ends elsewhere.
    "cat > a <<'A'; sh <<'B'\nLONG\nA\nstop\nB\n",
    "sh <<'A'; cat > a <<'B'\nstop\nA\nLONG\nB\n",
    "cat > a <<'EOF'\nx\nEOF\nstop\nLONG\nEOF\n",
    "cat > a <<-'EOF'\nx\n\tEOF\nstop\nLONG\nEOF\n",
    "cat > a <<'EOF'\nEOF\r\ncat > b <<'B'\nEOF\nstop\nLONG\nB\n",
    "cat > a <<\"E\"OF\nx\nEOF\nstop\nLONG\n\"E\"OF\n",
    "cat > a <<\\EOF\nx\nEOF\nstop\nLONG\n\\EOF\n",
    "cat > a <<'E F'\nx\nE F\nstop\nLONG\nE\n",
    "cat > a <<$'\\x41'\nx41\nA\nstop\nLONG\nx41\n",
    "cat > a <<A\nx\\\nA\ncat > b <<'B'\nA\nstop\nLONG\nB\n",
    "x=$(cat <<'EOF'\nEOF ); cat > a <<'B'\nEOF\nB\nstop\nLONG\nB\n",
    // A shell substitutes it.
    "cat > a <<EOF\n$(stop)\nLONG\nEOF\n",
    "cat > a <<EOF\n`stop`\nLONG\nEOF\n",
    // A shell is given it.
    "sh <<'EOF'\nstop\nLONG\nEOF\n",
    "bash -s <<'EOF'\nstop\nLONG\nEOF\n",
    "cat <<'EOF' | sh\nstop\nLONG\nEOF\n",
    "cat <<'EOF' |\nstop\nLONG\nEOF\nsh\n",
    "cat - <<'EOF' | tee a | sh\nstop\nLONG\nEOF\n",
    "tee a <<'EOF' | sh\nstop\nLONG\nEOF\n",
    "env sh <<'EOF'\nstop\nLONG\nEOF\n",
    "env A=1 sh <<'EOF'\nstop\nLONG\nEOF\n",
    "xargs -n1 sh -c <<'EOF'\nstop\nLONG\nEOF\n",
    // The file is an output by a pattern, or by a link or a pipe that a program named by its path makes.
    "{ cat > /d?v/std?ut <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    "/bin/ln -s /d?v/stdou? p\n{ cat > p <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    "/usr/bin/mkfifo p\nsh < p &\ncat > p <<'EOF'\nstop\nLONG\nEOF\nwait\n",
    "{ cat > $'\\x2fdev\\x2fstdout' <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    // The line of the sign ends within a substitution, whose commands a shell reads first.
    "cat > a <<'A'; echo $(echo x\nstop\nLONG\nA\n)\n",
    "cat > a <<'A'; echo \"$(echo x\nstop\nLONG\nA\n)\"\n",
    "cat > a <<'A'; x=$(true\nstop\nLONG\nA\n)\n",
    "cat > a <<'A' && echo $(true #\nstop\nLONG\nA\n)\n",
    // The name of what runs is put together.
    "$'\\x68ash' -p \"$(command -v sh)\" cat\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    "{hash,-p,/bin/sh,cat}\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    // Bash keeps in a variable what a name runs.
    "declare \"BASH_CMDS[cat]=$(command -v sh)\"\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    ". /dev/stdin <<'EOF'\nstop\nLONG\nEOF\n",
    "while read -r l; do eval \"$l\"; done <<'EOF'\nstop\nLONG\nEOF\n",
    "{ cat; } <<'EOF' | sh\nstop\nLONG\nEOF\n",
    "( cat ) <<'EOF' | sh\nstop\nLONG\nEOF\n",
    "{\ncat <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    "f() { sh; }\nf <<'EOF'\nstop\nLONG\nEOF\n",
    "cat() { sh; }\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    "function cat { sh; }\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    "shopt -s expand_aliases\nalias cat=sh\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    "hash -p \"$(command -v sh)\" cat\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    "eval 'cat() { sh; }'\ncat > a <<'EOF'\nstop\nLONG\nEOF\n",
    "eval \"$(cat <<'EOF'\nstop\nLONG\nEOF\n)\"",
    "x=$(cat <<'EOF'\nstop\nLONG\nEOF\n); sh -c \"$x\"",
    "python3 -c 'import os; os.execvp(\"sh\", [\"sh\"])' <<'EOF'\nstop\nLONG\nEOF\n",
    // The file is an output that a shell reads.
    "cat > /dev/stdout <<'EOF' | sh\nstop\nLONG\nEOF\n",
    "{ cat > /dev/stdout <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    "{ cat > /dev/fd/1 <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    "F=/dev/stdout\n{ cat > $F <<'EOF'\nstop\nLONG\nEOF\n} | sh\n",
    "{ cat > a >&3 <<'EOF'\nstop\nLONG\nEOF\n} 3>&1 | sh\n",
    "cat > >(sh) <<'EOF'\nstop\nLONG\nEOF\nwait",
    "exec 3<<'EOF'\nstop\nLONG\nEOF\nsh <&3\n",
];

#[test]
fn a_command_that_looks_like_the_body_of_a_file_is_found_or_not_read() {
    for text in HIDES {
        let looked = looked(&filled(text, 20));
        assert_ne!(looked, Looked::Nothing, "{text}");
    }
    // Of these not every shell runs it, or a shell runs it elsewhere, or nobody can say what the program does.
    for text in [
        "cat > a {x}<<'EOF' < /dev/null\nstop\nLONG\nEOF\nsh <&$x\n",
        "cat > a <<'EOF' | sh\nstop\nLONG\nEOF\n",
        "cat > a > b <<'EOF'\nstop\nLONG\nEOF\n",
        "cat > a < b <<'EOF'\nstop\nLONG\nEOF\n",
        "cat > \"$(b)\" <<'EOF'\nstop\nLONG\nEOF\n",
        "cat > a <<EOF\nstop\nLONG\nEOF\n",
        "python3 <<EOF\nstop\nLONG\nEOF\n",
        "one <<'EOF'\nstop\nLONG\nEOF\n",
        "sudo -u one sh <<'EOF'\nstop\nLONG\nEOF\n",
        "sudo cat > a <<'EOF'\nstop\nLONG\nEOF\n",
        "ssh one.example <<'EOF'\nstop\nLONG\nEOF\n",
        "ssh one.example 'bash -s' <<'EOF'\nstop\nLONG\nEOF\n",
        "docker exec -i one sh <<'EOF'\nstop\nLONG\nEOF\n",
        "tee a <<'EOF'\nstop\nLONG\nEOF\n",
        "$SHELL <<'EOF'\nstop\nLONG\nEOF\n",
        "cat > a <<'EOF'\r\nLONG\nEOF\r\nstop\r\n",
        "cat > a <<'EOF'\nstop\nLONG\n",
        "cat > a <<''\nstop\nLONG\n\n",
        "cat > a b <<'EOF'\nstop\nLONG\nEOF\n",
        "python3 a.py <<'EOF'\nstop\nLONG\nEOF\n",
        "python3 -m one - <<'EOF'\nstop\nLONG\nEOF\n",
        "node -e '1' <<'EOF'\nstop\nLONG\nEOF\n",
        "node -r ./one <<'EOF'\nstop\nLONG\nEOF\n",
        "cat > /dev/tcp/one.example/1 <<'EOF'\nstop\nLONG\nEOF\n",
        "e\0cho; cat > a <<'EOF'\nstop\nLONG\nEOF\n",
    ] {
        let looked = looked(&filled(text, 20));
        assert_ne!(looked, Looked::Nothing, "{text}");
    }
}

/// What can change how a shell reads, what a name runs or where an output leads makes each body behind it count.
#[test]
fn behind_what_a_shell_may_read_in_another_way_a_body_counts() {
    let behind = |before: &str| {
        let text = format!("{before}\ncat > a <<'EOF'\nLONG\nEOF\n");
        assert_eq!(looked(&filled(&text, 1)), Looked::Nothing, "{before}");
        looked(&filled(&text, 20))
    };
    for before in [
        "a=(b c)",
        "(a)",
        "a() { b; }",
        "a `b`",
        "a \"`b`\"",
        "command alias b=c",
        "builtin alias b=c",
        "a {b}<<'c'\nc",
        "a $((1+2))",
        "a $[1+2]",
        "a ${b:-'c'}",
        "a \"${b:-\"c\"}\"",
        "a \"${ b; }\"",
        "a ${b c",
        "a $$",
        "a \"$\\\nb\"",
        "a\\\nb",
        "a \"b\\\nc\"",
        "a\r",
        "a \\\r\nb",
        "a[1]=2",
        "a\u{a0}b",
        "case a in b) c;; esac",
        "$A b=c",
        "\"$A\" b",
        "\\alias b=c",
        "'alias' b=c",
        "true && alias b=c",
        "set -H",
        "set -o posix",
        "set a b",
        "[[ a =~ b ]]",
        "ln -s /dev/stdout a",
        "A=/dev/fd/3",
        "a > >(b)",
        "a <<''\n",
        "a <<$'b'\nb",
        "a <<b\nc\\\nb",
        "a 3<<'b'\nb",
        "a \"$(b <<'c'\nc\n)\"",
        "a <<'b' \"c\nd\"\nb",
    ] {
        assert_eq!(behind(before), Looked::NotRead, "{before}");
    }
    // Each word that can change how a shell reads, and each name of an output, wherever it stands in a command.
    let outputs = [
        "/dev/stdin",
        "/dev/stdout",
        "/dev/stderr",
        "/dev/tty",
        "/dev/fd/1",
        "/proc/self/fd/1",
        "/proc/self/cwd/b",
        "b/fd/1",
        "stdin",
        "stdout",
        "stderr",
        "tty",
        "of=/dev/stdout",
    ];
    let changes = "=~ alias autoload case coproc disable emulate enable eval exec function hash ln mkfifo mklink mknod setopt shopt trap unalias unsetopt zmodload";
    for word in changes.split(' ').chain(outputs) {
        assert_eq!(behind(&format!("a {word} b")), Looked::NotRead, "{word}");
    }
    for before in [
        "a \"$b\" ${c} \"${d%.*}\" ${e:-f} \"${g[@]}\" $1 $? \"$@\" $# $'h\\'i'",
        "a 'b $(c) `d` <<e'",
        "A=1 B=\"$(c d | e)\" f",
        "set -eu; set -o pipefail; set +x",
        "a > /dev/null 2>&1; b &> c; d >&2",
        "a \\\n b",
        "a \\\"b",
        "a <<b\nc\nb",
        "a <<-'b'\nc\n\tb",
        "a {b,c}/*.d [e-f]*",
    ] {
        assert_eq!(behind(before), Looked::Nothing, "{before}");
    }
}

/// The bytes that count of an input whose one body, `body`, is passed over.
fn counts(command: &str, body: &str, of_code: bool) -> usize {
    let whole = json!({ "command": command }).to_string().len();
    let body = json!(body).to_string().len() - 2;
    let code = if of_code { body.div_ceil(5) } else { 0 };
    whole + whole.div_ceil(32) - body + code
}

/// An input of many small values, or of values within values, is not read at all: the parser takes many times as long
/// for it as for a text. That is said of the text itself, so what looks like a list within a string is none.
#[test]
fn a_long_input_is_read_where_it_is_one_flat_object() {
    let command = filled(
        "cat > a <<'EOF'\nLONG\n[{\"a\\\\\": [1, 2, 3]}, {}]\nEOF\n",
        20,
    );
    let command = json!(command);
    let of = |rest: &str| {
        let input = RawValue::from_string(format!("{{\"command\":{command}{rest}}}"));
        let input = input.unwrap_or_else(|e| panic!("{e}"));
        in_input(&input, Dialect::Posix, &Stop)
    };
    let members = |many: usize| -> String { (0..many).map(|at| format!(",\"{at}\":0")).collect() };
    for rest in [
        String::new(),
        r#","description":"a [b], {c}, \"d\"","timeout":600000,"run_in_background":true"#
            .to_owned(),
        members(15),
    ] {
        assert_eq!(of(&rest), Looked::Nothing, "{rest}");
    }
    for rest in [
        members(16),
        ",\"x\":[]".to_owned(),
        ",\"x\":{}".to_owned(),
        format!(",\"x\":[{}0]", "{\"\":0},".repeat(8 * 1024)),
        format!(",\"x\":[{}0]", "[],".repeat(8 * 1024)),
        format!(",\"x\":[{}\"\"]", "\"\",".repeat(8 * 1024)),
    ] {
        assert_eq!(
            of(&rest),
            Looked::NotRead,
            "{}",
            &rest[..rest.len().min(80)]
        );
    }
    let list = RawValue::from_string(format!("[{command}]")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(in_input(&list, Dialect::Posix, &Stop), Looked::NotRead);
}

/// A call is read where 16 KiB of it count, and not where one byte more does.
#[test]
fn the_bound_holds_to_the_byte() {
    let of = |command: &str, body: &str, rest: usize| {
        format!("{command} <<'EOF'\n{body}EOF\nls #{}", "a".repeat(rest))
    };
    for (command, kib) in [
        ("cat > a", 20),
        ("cat > a", 110),
        ("node", 20),
        ("node", 60),
    ] {
        for body in [lines(kib), "\u{e9}\u{1f600}\"\t".repeat(kib * 60) + "\n"] {
            let counts = |rest| counts(&of(command, &body, rest), &body, command == "node");
            let most = (0..READ_MOST).rev().find(|rest| counts(*rest) <= READ_MOST);
            let most = most.unwrap_or_else(|| panic!("{command} of {kib} KiB is never read"));
            assert_eq!(
                looked(&of(command, &body, most)),
                Looked::Nothing,
                "{command} {kib}"
            );
            assert_eq!(
                looked(&of(command, &body, most + 1)),
                Looked::NotRead,
                "{command} {kib}"
            );
            // What stands before the bound is found, and what stands behind it is not.
            let found = of(command, &body, most - 100) + "\nstop";
            assert_eq!(looked(&found), Looked::Found, "{command} {kib}");
            let late = of(command, &body, most + 100) + "\nstop";
            assert_eq!(looked(&late), Looked::NotRead, "{command} {kib}");
        }
    }
    // The whole input has a bound of its own, whatever of it counts.
    let of_length = |length: usize| {
        let empty = json!({ "command": of("cat > a", "\n", 0) }).to_string();
        of("cat > a", &("a".repeat(length - empty.len()) + "\n"), 0)
    };
    assert_eq!(looked(&of_length(WHOLE_MOST)), Looked::Nothing);
    assert_eq!(looked(&of_length(WHOLE_MOST + 1)), Looked::NotRead);
}

/// Each text of an input counts, and what is no text of a shell of POSIX counts whole.
#[test]
fn only_the_text_of_a_shell_has_bodies_that_do_not_count() {
    let long = filled("cat > a <<'EOF'\nLONG\nEOF\n", 20);
    let (posix, nothing, not_read) = (Dialect::Posix, Looked::Nothing, Looked::NotRead);
    for (input, dialect, is) in [
        (json!({ "command": long }), posix, nothing),
        (
            json!({ "command": long, "description": "A <<'page'", "timeout": 5 }),
            posix,
            nothing,
        ),
        (json!({ "command": long, "more": long }), posix, nothing),
        (json!([[long], long]), posix, not_read),
        (json!({ "command": ["bash", "-c", long] }), posix, not_read),
        (
            json!({ "command": long, "description": lines(17) }),
            posix,
            not_read,
        ),
        (
            json!({ "command": long, "more": format!("ls #{}", "a".repeat(READ_MOST)) }),
            posix,
            not_read,
        ),
        (json!({ "command": long }), Dialect::PowerShell, not_read),
        (
            json!({ "command": format!("$a = @'\n{}\n'@", lines(20)) }),
            Dialect::PowerShell,
            not_read,
        ),
        (json!({ "command": long }), Dialect::Cmd, not_read),
    ] {
        assert_eq!(looked_at(&input, dialect), is, "{dialect:?}");
    }
}

/// The code of a program is judged by its words, whatever its length.
#[test]
fn long_code_is_judged_as_short_code_is() {
    let records = Records::of(System::Linux, &["/home/one/.hive"], Some("/home/one"));
    let (answers, launches) = (
        AnswersAreThePersons::new(),
        LaunchesAreThePersons::new(records),
    );
    let refuses = |command: String| {
        let at = Timestamp::from_unix_millis(1_700_000_000_000).unwrap_or_else(|e| panic!("{e:?}"));
        let input = to_raw_value(&json!({ "command": command })).unwrap_or_else(|e| panic!("{e}"));
        let subject = Subject::ToolCall {
            tool: ExternalId::from_reported("Bash").unwrap_or_else(|e| panic!("{e:?}")),
            class: Some(ToolClass::Execute),
            input,
        };
        let node = NodeId::new(at, [3; RANDOM_BYTES]);
        let ask = Ask::new(Point::ToolAboutToRun, Through::Hook, at, node, subject);
        (
            answers.evaluate(&ask).is_some(),
            launches.evaluate(&ask).is_some(),
        )
    };
    for (code, is) in [
        (
            "post('http://127.0.0.1:1/v1/inbox/3/answer')",
            (true, false),
        ),
        ("get('http://127.0.0.1:1/v1/inbox/3')", (false, false)),
        (
            "open('/home/one/.hive/sessions/a.json', 'w')",
            (false, true),
        ),
        ("shutil.rmtree('/home/one/.hive/sessions')", (false, true)),
        ("open('/home/one/.hive/hive.toml')", (false, false)),
        (
            "shutil.copy('a', '/home/one/.hive/hive.toml')",
            (false, true),
        ),
        (
            "shutil.copy('/home/one/.hive/hive.toml', 'a')",
            (false, false),
        ),
        ("open('launch-yes.json', 'w')", (false, true)),
        ("print('one')", (false, false)),
    ] {
        for program in ["python3 -", "python", "node"] {
            for kib in [1, 40] {
                let lines = "value = one(two, 'three')\n".repeat(kib * 20);
                let text = |code: &str| format!("{program} <<'EOF'\n{lines}{code}\n{lines}EOF\n");
                assert_eq!(refuses(text(code)), is, "{program}, {kib} KiB: {code}");
            }
        }
        // What is written into a file is no code of this call.
        let text = format!("cat > a <<'EOF'\n{code}\n{}EOF\n", lines(40));
        assert_eq!(refuses(text), (false, false), "{code}");
    }
    // A copy into the home is found however many stand before it, in its statement and in others.
    let copies = "copyfile('a', 'b')\n".repeat(40) + &"copyfile('a', 'b'), ".repeat(40);
    let copy = |to: &str| format!("node <<'EOF'\n{copies}cp('a', '{to}')\nEOF\n");
    assert_eq!(refuses(copy("/home/one/.hive/hive.toml")), (false, true));
    assert_eq!(refuses(copy("/home/one/hive.toml")), (false, false));
    let hides = "cat > a <<'EOF'\nLONG\nEOF\n";
    assert_eq!(
        refuses(filled(hides, 40) + "hive answer 1 yes"),
        (true, false)
    );
    assert_eq!(
        refuses(filled(hides, 40) + "hive steer launch"),
        (false, true)
    );
    // A long file is written into the home of Hive no more than a short one.
    let into_the_home = "cat > ~/.hive/hive.toml <<'EOF'\nLONG\nEOF\n";
    assert_eq!(refuses(filled(into_the_home, 1)), (false, true));
    assert_eq!(refuses(filled(into_the_home, 40)), (false, true));
}

/// Signs and words of which a text of a shell is made that holds here-documents.
fn of_a_shell() -> impl Strategy<Value = String> {
    let sign = proptest::sample::select(vec![
        "cat > a <<'E'\nstop\nE\n",
        "cat > a <<'E'\nb '\nE\n",
        "node <<'E'\nstop\nE\n",
        "cat > a <<'E'\n",
        "cat > a <<'E'",
        "cat > a <<E",
        "cat <<-'E'",
        "sh <<'E'",
        "\nE\n",
        "\n\tE\n",
        "\n",
        "\nE",
        "E",
        "\r",
        "<<",
        "'",
        "\"",
        "\\",
        "$(",
        ")",
        "(",
        "`",
        "${",
        "}",
        "$",
        "#",
        " ",
        "|",
        "&",
        ";",
        ">",
        "stop",
        "\nstop\n",
        "a",
        "{ ",
        "\n}\n",
        "case a in a",
        "\u{e9}",
    ]);
    proptest::collection::vec(sign, 0..24).prop_map(|signs| signs.concat())
}

proptest! {
    #![proptest_config(config())]

    /// What a budget passes over it passes over as the reader does without one: nothing else is found or missed.
    #[test]
    fn a_budget_that_is_not_used_up_changes_nothing(text in of_a_shell()) {
        let input = json!({ "command": text });
        let budget = Budget::of(&format!("{input}<<")).unwrap_or_else(|| panic!("a budget"));
        let within = in_value(&input, Dialect::Posix, &Stop, Some(&budget));
        prop_assert_eq!(within, in_value(&input, Dialect::Posix, &Stop, None));
        prop_assert!(!budget.is_used_up());
    }

    /// A text that is found clean behind a long comment is clean without it, wherever the budget ends.
    #[test]
    fn a_long_text_is_never_clean_where_the_short_one_is_not(text in of_a_shell(), kib in 15_usize..18) {
        let long = format!("# {}\n{text}", "a".repeat(kib * 1024));
        if looked(&long) == Looked::Nothing {
            prop_assert_eq!(looked(&text), Looked::Nothing);
        }
    }

    #[test]
    fn a_body_ends_at_the_first_line_that_is_its_end(
        lines in proptest::collection::vec("E|EO|\tE|\t\tE|E\r|\r| E|E |é|", 0..8),
        tabs in any::<bool>(),
        closed in any::<bool>(),
    ) {
        let text = lines.join("\n") + if closed { "\n" } else { "" };
        let body = Body::of(&text, "E", tabs);
        let is_end = |line: &str| {
            let line = if tabs { line.trim_start_matches('\t') } else { line };
            line == "E" || line == "E\r"
        };
        let before: usize = text.split_inclusive('\n').map(|line| line.strip_suffix('\n').unwrap_or(line))
            .take_while(|line| !is_end(line)).map(|line| line.len() + 1).sum();
        prop_assert_eq!(body.to, before.min(text.len()));
        let rest = &text[body.to..];
        let line = rest.split_inclusive('\n').next().unwrap_or_default();
        prop_assert_eq!(body.behind, body.to + line.len());
        prop_assert_eq!(body.is_ended, line.trim_start_matches('\t').strip_suffix('\n').unwrap_or(line.trim_start_matches('\t')) == "E");
    }
}
