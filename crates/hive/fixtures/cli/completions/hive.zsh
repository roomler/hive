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
            (list)
_arguments "${_arguments_options[@]}" : \
'--limit=[A word of the fixed table\: it says what it is.]:n:_default' \
'--state=[A word of the fixed table\: it says what it is.]:state:(live ended)' \
'--order=[A word of the fixed table\: it says what it is.]:order:(new old)' \
'--since=[A word of the fixed table\: it says what it is.]:day:_default' \
'--after=[A word of the fixed table\: it says what it is.]:cursor:_default' \
'--next=[A word of the fixed table\: it says what it is.]:next:_default' \
'*--session=[A word of the fixed table\: it says what it is.]:session:_default' \
'--agent=[A word of the fixed table\: it says what it is.]:agent:_default' \
'--note=[A word of the fixed table\: it says what it is.]:note:_default' \
'--run=[A word of the fixed table\: it says what it is.]:run:_default' \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'*--loud[A word of the fixed table\: it says what it is.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
'(--json)--tree[A word of the fixed table\: it says what it is.]' \
'::<run> -- A word of the fixed table\: it says what it is.:_default' \
&& ret=0
;;
(pick)
_arguments "${_arguments_options[@]}" : \
'--into=[A word of the fixed table\: it says what it is.]:path:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
':<what> -- A word of the fixed table\: it says what it is.:(first second)' \
'::<file> -- A word of the fixed table\: it says what it is.:_default' \
&& ret=0
;;
(passed-on)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--until-done[A word of the fixed table\: it says what it is.]' \
'::<what> -- A word of the fixed table\: it says what it is.:(start stop)' \
&& ret=0
;;
(group)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
":: :_hive__subcmd__group_commands" \
"*::: :->group" \
&& ret=0

    case $state in
    (group)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:hive-group-command-$line[1]:"
        case $line[1] in
            (report)
_arguments "${_arguments_options[@]}" : \
'--by=[A word of the fixed table\: it says what it is.]:by:(rule role)' \
'--project=[Narrows to these projects, by path or id, a parent with its subtree.]:a,b:_default' \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--json[Prints the answers of the API as one line of JSON.]' \
&& ret=0
;;
(inner-group)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
":: :_hive__subcmd__group__subcmd__inner-group_commands" \
"*::: :->inner-group" \
&& ret=0

    case $state in
    (inner-group)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:hive-group-inner-group-command-$line[1]:"
        case $line[1] in
            (leaf)
_arguments "${_arguments_options[@]}" : \
'-h[Shows the help of the command.]' \
'--help[Shows the help of the command.]' \
'--all[A word of the fixed table\: it says what it is.]' \
'*::<folder> -- A word of the fixed table\: it says what it is.:_default' \
&& ret=0
;;
        esac
    ;;
esac
;;
        esac
    ;;
esac
;;
        esac
    ;;
esac
}

(( $+functions[_hive_commands] )) ||
_hive_commands() {
    local commands; commands=(
'list:Lists what the daemon holds\: today'\''s, and older.' \
'pick:Picks one of two\: the first, or the second.' \
'passed-on:Reads its own words, which the engine passes on.' \
'group:Groups two commands.' \
    )
    _describe -t commands 'hive commands' commands "$@"
}
(( $+functions[_hive__subcmd__group_commands] )) ||
_hive__subcmd__group_commands() {
    local commands; commands=(
'report:The report of the group.' \
'inner-group:A group in a group.' \
    )
    _describe -t commands 'hive group commands' commands "$@"
}
(( $+functions[_hive__subcmd__group__subcmd__inner-group_commands] )) ||
_hive__subcmd__group__subcmd__inner-group_commands() {
    local commands; commands=(
'leaf:A command two groups deep.' \
    )
    _describe -t commands 'hive group inner-group commands' commands "$@"
}
(( $+functions[_hive__subcmd__group__subcmd__inner-group__subcmd__leaf_commands] )) ||
_hive__subcmd__group__subcmd__inner-group__subcmd__leaf_commands() {
    local commands; commands=()
    _describe -t commands 'hive group inner-group leaf commands' commands "$@"
}
(( $+functions[_hive__subcmd__group__subcmd__report_commands] )) ||
_hive__subcmd__group__subcmd__report_commands() {
    local commands; commands=()
    _describe -t commands 'hive group report commands' commands "$@"
}
(( $+functions[_hive__subcmd__list_commands] )) ||
_hive__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'hive list commands' commands "$@"
}
(( $+functions[_hive__subcmd__passed-on_commands] )) ||
_hive__subcmd__passed-on_commands() {
    local commands; commands=()
    _describe -t commands 'hive passed-on commands' commands "$@"
}
(( $+functions[_hive__subcmd__pick_commands] )) ||
_hive__subcmd__pick_commands() {
    local commands; commands=()
    _describe -t commands 'hive pick commands' commands "$@"
}

if [ "$funcstack[1]" = "_hive" ]; then
    _hive "$@"
else
    compdef _hive hive
fi
