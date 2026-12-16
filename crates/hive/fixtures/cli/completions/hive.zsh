#compdef hive

autoload -U is-at-least

_hive() {
    typeset -A opt_args
    typeset -a _arguments_options
    local ret=1

    if is-at-least 5.2; then
        _arguments_options=(-s -S -C)
    else
        _arguments_options=(-s -C)
    fi

    local context curcontext="$curcontext" state line
    _arguments "${_arguments_options[@]}" : \
":: :_hive_commands" \
"*::: :->hive" \
&& ret=0
    case $state in
    (hive)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:hive-command-$line[1]:"
        case $line[1] in
            (status)
_arguments "${_arguments_options[@]}" : \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
&& ret=0
;;
(inbox)
_arguments "${_arguments_options[@]}" : \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
&& ret=0
;;
(runs)
_arguments "${_arguments_options[@]}" : \
'--limit=[Shows at most this many, 100 where it is not given.]:n:_default' \
'--next=[Shows the page that the page before named.]:next:_default' \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--ended[Shows the runs that have ended.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
'(--ended)--live[Shows the runs that have not ended.]' \
&& ret=0
;;
(tree)
_arguments "${_arguments_options[@]}" : \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
'(--json)--mermaid[Prints the tree as Mermaid text, for a ticket.]' \
'::<run> -- The run, by its id or its name\: the newest run where none is named.:_default' \
&& ret=0
;;
(sessions)
_arguments "${_arguments_options[@]}" : \
'--run=[Shows the sessions of one run, by its id or its name.]:run:_default' \
'--state=[Shows the sessions in these states, split at commas.]:state:(starting running idle waiting compacting ended lost)' \
'--limit=[Shows at most this many, 100 where it is not given.]:n:_default' \
'--next=[Shows the page that the page before named.]:next:_default' \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--needs-you[Shows the sessions that wait for the person.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
&& ret=0
;;
(events)
_arguments "${_arguments_options[@]}" : \
'--after=[Starts after this cursor\: from the start, or the newest with --follow.]:cursor:_default' \
'--run=[Shows the events of one run, by its id or its name.]:run:_default' \
'--session=[Shows the events of one session.]:session:_default' \
'--kind=[Shows the events of these kinds or families, split at commas.]:kind:_default' \
'--limit=[Shows at most this many, 100 where it is not given.]:n:_default' \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
'(--limit)--follow[Prints each event as it comes, until it is stopped.]' \
&& ret=0
;;
(cost)
_arguments "${_arguments_options[@]}" : \
'--by=[Groups by these keys, split at commas, in their order.]:by:(project run agent session tier role account node model harness day)' \
'--from=[Counts from this day on, in the zone of the installation.]:day:_default' \
'--to=[Counts up to this day, included.]:day:_default' \
'--run=[Counts one run, by its id or its name.]:run:_default' \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
'(--from --to)--today[Counts today alone.]' \
&& ret=0
;;
(accounts)
_arguments "${_arguments_options[@]}" : \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
&& ret=0
;;
(cache)
_arguments "${_arguments_options[@]}" : \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
&& ret=0
;;
(daemon)
_arguments "${_arguments_options[@]}" : \
'--home=[The home, in place of HIVE_HOME.]:path:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--until-stdin-ends[Stops when the standard input ends.]' \
'--detached[Writes to the logs of the home and holds no console.]' \
'--dev[Admits the dev server of the web UI, or the origin named after it.]' \
'::<what> -- What to do with the daemon of the home, alone; with none it serves here.:(start stop restart status install uninstall)' \
&& ret=0
;;
(tui)
_arguments "${_arguments_options[@]}" : \
'--project=[Narrows to these projects, by path or id; else to those chosen last.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
&& ret=0
;;
(open)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--print[Prints the address with its code, and starts no browser.]' \
&& ret=0
;;
(router)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
":: :_hive__subcmd__router_commands" \
"*::: :->router" \
&& ret=0

    case $state in
    (router)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:hive-router-command-$line[1]:"
        case $line[1] in
            (report)
_arguments "${_arguments_options[@]}" : \
'--by=[What a row is\: a rule, a role, a project or a session.]:by:(rule role project session)' \
'--project=[Narrows to these projects, by their ids split at commas.]:project:_default' \
'--run=[Narrows to this run, by its id.]:run:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'(--by)--json[Prints each session as the daemon gave it, one to a line.]' \
&& ret=0
;;
        esac
    ;;
esac
;;
(detect)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--all[Lists the findings of every detector, the ones that are off as well.]' \
':<run> -- The run, by its id or its name; rate <run> <n> right|wrong rates a finding, ratings lists the ratings.:_default' \
&& ret=0
;;
(check)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the report as one line of JSON.]' \
'*::<folder> -- A folder in a repository to check, beside the home; the current one where none is named.:_default' \
&& ret=0
;;
(db)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
':<what> -- check reads the whole database and says what is wrong; backup copies it into <file>.:(check backup)' \
'::<file> -- The file of the backup, which is not there yet.:_default' \
&& ret=0
;;
(completions)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
':<shell> -- bash, zsh, fish or powershell.:(bash zsh fish powershell)' \
&& ret=0
;;
        esac
    ;;
esac
}

(( $+functions[_hive_commands] )) ||
_hive_commands() {
    local commands; commands=(
'status:What needs you, what runs, the limits and today'\''s spend.' \
'inbox:What needs you, as a numbered list.' \
'runs:The runs, newest first, with their time, cost and state.' \
'tree:One run as a tree of cards, with their durations and cost.' \
'sessions:The sessions, newest first, with their state and placement.' \
'events:The log of events, and with --follow each one as it comes.' \
'cost:What the requests cost, by tier, role, project, account or day.' \
'accounts:The accounts in their order, with the observed limits.' \
'cache:Sessions about to go cold, and what a cold start would cost.' \
'daemon:Runs the daemon of the home, or starts, stops or asks it.' \
'tui:The terminal cockpit.' \
'open:Opens the web UI in the browser.' \
'router:The router in shadow mode, and its report.' \
'detect:The findings of the analyser.' \
'check:Checks the definitions of the home and of a repository.' \
'db:The event store\: its backup and its checks.' \
'completions:Completions of the commands, for bash, zsh, fish or PowerShell.' \
    )
    _describe -t commands 'hive commands' commands "$@"
}
(( $+functions[_hive__subcmd__accounts_commands] )) ||
_hive__subcmd__accounts_commands() {
    local commands; commands=()
    _describe -t commands 'hive accounts commands' commands "$@"
}
(( $+functions[_hive__subcmd__cache_commands] )) ||
_hive__subcmd__cache_commands() {
    local commands; commands=()
    _describe -t commands 'hive cache commands' commands "$@"
}
(( $+functions[_hive__subcmd__check_commands] )) ||
_hive__subcmd__check_commands() {
    local commands; commands=()
    _describe -t commands 'hive check commands' commands "$@"
}
(( $+functions[_hive__subcmd__completions_commands] )) ||
_hive__subcmd__completions_commands() {
    local commands; commands=()
    _describe -t commands 'hive completions commands' commands "$@"
}
(( $+functions[_hive__subcmd__cost_commands] )) ||
_hive__subcmd__cost_commands() {
    local commands; commands=()
    _describe -t commands 'hive cost commands' commands "$@"
}
(( $+functions[_hive__subcmd__daemon_commands] )) ||
_hive__subcmd__daemon_commands() {
    local commands; commands=()
    _describe -t commands 'hive daemon commands' commands "$@"
}
(( $+functions[_hive__subcmd__db_commands] )) ||
_hive__subcmd__db_commands() {
    local commands; commands=()
    _describe -t commands 'hive db commands' commands "$@"
}
(( $+functions[_hive__subcmd__detect_commands] )) ||
_hive__subcmd__detect_commands() {
    local commands; commands=()
    _describe -t commands 'hive detect commands' commands "$@"
}
(( $+functions[_hive__subcmd__events_commands] )) ||
_hive__subcmd__events_commands() {
    local commands; commands=()
    _describe -t commands 'hive events commands' commands "$@"
}
(( $+functions[_hive__subcmd__inbox_commands] )) ||
_hive__subcmd__inbox_commands() {
    local commands; commands=()
    _describe -t commands 'hive inbox commands' commands "$@"
}
(( $+functions[_hive__subcmd__open_commands] )) ||
_hive__subcmd__open_commands() {
    local commands; commands=()
    _describe -t commands 'hive open commands' commands "$@"
}
(( $+functions[_hive__subcmd__router_commands] )) ||
_hive__subcmd__router_commands() {
    local commands; commands=(
'report:What the rules would have chosen, and what it would have cost.' \
    )
    _describe -t commands 'hive router commands' commands "$@"
}
(( $+functions[_hive__subcmd__router__subcmd__report_commands] )) ||
_hive__subcmd__router__subcmd__report_commands() {
    local commands; commands=()
    _describe -t commands 'hive router report commands' commands "$@"
}
(( $+functions[_hive__subcmd__runs_commands] )) ||
_hive__subcmd__runs_commands() {
    local commands; commands=()
    _describe -t commands 'hive runs commands' commands "$@"
}
(( $+functions[_hive__subcmd__sessions_commands] )) ||
_hive__subcmd__sessions_commands() {
    local commands; commands=()
    _describe -t commands 'hive sessions commands' commands "$@"
}
(( $+functions[_hive__subcmd__status_commands] )) ||
_hive__subcmd__status_commands() {
    local commands; commands=()
    _describe -t commands 'hive status commands' commands "$@"
}
(( $+functions[_hive__subcmd__tree_commands] )) ||
_hive__subcmd__tree_commands() {
    local commands; commands=()
    _describe -t commands 'hive tree commands' commands "$@"
}
(( $+functions[_hive__subcmd__tui_commands] )) ||
_hive__subcmd__tui_commands() {
    local commands; commands=()
    _describe -t commands 'hive tui commands' commands "$@"
}

if [ "$funcstack[1]" = "_hive" ]; then
    _hive "$@"
else
    compdef _hive hive
fi
