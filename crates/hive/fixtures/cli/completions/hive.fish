# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_hive_global_optspecs
    string join \n
end

function __fish_hive_needs_command
    # Figure out if the current invocation already has a command.
    set -l cmd (commandline -opc)
    set -e cmd[1]
    argparse -s (__fish_hive_global_optspecs) -- $cmd 2>/dev/null
    or return
    if set -q argv[1]
        # Also print the command, so this can be used to figure out what it is.
        echo $argv[1]
        return 1
    end
    return 0
end

function __fish_hive_using_subcommand
    set -l cmd (__fish_hive_needs_command)
    test -z "$cmd"
    and return 1
    contains -- $cmd[1] $argv
end

complete -c hive -n "__fish_hive_needs_command" -f -a "status" -d 'What needs you, what runs, the limits and today\'s spend.'
complete -c hive -n "__fish_hive_needs_command" -f -a "inbox" -d 'What needs you, as a numbered list.'
complete -c hive -n "__fish_hive_needs_command" -f -a "runs" -d 'The runs, newest first, with their time, cost and state.'
complete -c hive -n "__fish_hive_needs_command" -f -a "tree" -d 'One run as a tree of cards, with their durations and cost.'
complete -c hive -n "__fish_hive_needs_command" -f -a "sessions" -d 'The sessions, newest first, with their state and placement.'
complete -c hive -n "__fish_hive_needs_command" -f -a "events" -d 'The log of events, and with --follow each one as it comes.'
complete -c hive -n "__fish_hive_needs_command" -f -a "cost" -d 'What the requests cost, by tier, role, project, account or day.'
complete -c hive -n "__fish_hive_needs_command" -f -a "accounts" -d 'The accounts in their order, with the observed limits.'
complete -c hive -n "__fish_hive_needs_command" -f -a "cache" -d 'Sessions about to go cold, and what a cold start would cost.'
complete -c hive -n "__fish_hive_needs_command" -f -a "daemon" -d 'Runs the daemon of the home, or starts, stops or asks it.'
complete -c hive -n "__fish_hive_needs_command" -f -a "tui" -d 'The terminal cockpit.'
complete -c hive -n "__fish_hive_needs_command" -f -a "open" -d 'Opens the web UI in the browser.'
complete -c hive -n "__fish_hive_needs_command" -f -a "router" -d 'The router in shadow mode, and its report.'
complete -c hive -n "__fish_hive_needs_command" -f -a "detect" -d 'The findings of the analyser.'
complete -c hive -n "__fish_hive_needs_command" -f -a "check" -d 'Checks the definitions of the home and of a repository.'
complete -c hive -n "__fish_hive_needs_command" -f -a "db" -d 'The event store: its backup and its checks.'
complete -c hive -n "__fish_hive_needs_command" -f -a "completions" -d 'Completions of the commands, for bash, zsh, fish or PowerShell.'
complete -c hive -n "__fish_hive_using_subcommand status" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand status" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand status" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand inbox" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand inbox" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand inbox" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand runs" -l limit -d 'Shows at most this many, 100 where it is not given.' -r
complete -c hive -n "__fish_hive_using_subcommand runs" -l next -d 'Shows the page that the page before named.' -r
complete -c hive -n "__fish_hive_using_subcommand runs" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand runs" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand runs" -l ended -d 'Shows the runs that have ended.'
complete -c hive -n "__fish_hive_using_subcommand runs" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand runs" -l live -d 'Shows the runs that have not ended.'
complete -c hive -n "__fish_hive_using_subcommand tree" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand tree" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand tree" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand tree" -l mermaid -d 'Prints the tree as Mermaid text, for a ticket.'
complete -c hive -n "__fish_hive_using_subcommand sessions" -l run -d 'Shows the sessions of one run, by its id or its name.' -r
complete -c hive -n "__fish_hive_using_subcommand sessions" -l state -d 'Shows the sessions in these states, split at commas.' -r -f -a "starting\t''
running\t''
idle\t''
waiting\t''
compacting\t''
ended\t''
lost\t''"
complete -c hive -n "__fish_hive_using_subcommand sessions" -l limit -d 'Shows at most this many, 100 where it is not given.' -r
complete -c hive -n "__fish_hive_using_subcommand sessions" -l next -d 'Shows the page that the page before named.' -r
complete -c hive -n "__fish_hive_using_subcommand sessions" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand sessions" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand sessions" -l needs-you -d 'Shows the sessions that wait for the person.'
complete -c hive -n "__fish_hive_using_subcommand sessions" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand events" -l after -d 'Starts after this cursor: from the start, or the newest with --follow.' -r
complete -c hive -n "__fish_hive_using_subcommand events" -l run -d 'Shows the events of one run, by its id or its name.' -r
complete -c hive -n "__fish_hive_using_subcommand events" -l session -d 'Shows the events of one session.' -r
complete -c hive -n "__fish_hive_using_subcommand events" -l kind -d 'Shows the events of these kinds or families, split at commas.' -r
complete -c hive -n "__fish_hive_using_subcommand events" -l limit -d 'Shows at most this many, 100 where it is not given.' -r
complete -c hive -n "__fish_hive_using_subcommand events" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand events" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand events" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand events" -l follow -d 'Prints each event as it comes, until it is stopped.'
complete -c hive -n "__fish_hive_using_subcommand cost" -l by -d 'Groups by these keys, split at commas, in their order.' -r -f -a "project\t''
run\t''
agent\t''
session\t''
tier\t''
role\t''
account\t''
node\t''
model\t''
harness\t''
day\t''"
complete -c hive -n "__fish_hive_using_subcommand cost" -l from -d 'Counts from this day on, in the zone of the installation.' -r
complete -c hive -n "__fish_hive_using_subcommand cost" -l to -d 'Counts up to this day, included.' -r
complete -c hive -n "__fish_hive_using_subcommand cost" -l run -d 'Counts one run, by its id or its name.' -r
complete -c hive -n "__fish_hive_using_subcommand cost" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand cost" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand cost" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand cost" -l today -d 'Counts today alone.'
complete -c hive -n "__fish_hive_using_subcommand accounts" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand accounts" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand accounts" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand cache" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand cache" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand cache" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand daemon" -l home -d 'The home, in place of HIVE_HOME.' -r
complete -c hive -n "__fish_hive_using_subcommand daemon" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand daemon" -l until-stdin-ends -d 'Stops when the standard input ends.'
complete -c hive -n "__fish_hive_using_subcommand daemon" -l detached -d 'Writes to the logs of the home and holds no console.'
complete -c hive -n "__fish_hive_using_subcommand daemon" -l dev -d 'Admits the dev server of the web UI, or the origin named after it.'
complete -c hive -n "__fish_hive_using_subcommand tui" -l project -d 'Narrows to these projects, by path or id; else to those chosen last.' -r
complete -c hive -n "__fish_hive_using_subcommand tui" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand open" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand open" -l print -d 'Prints the address with its code, and starts no browser.'
complete -c hive -n "__fish_hive_using_subcommand router; and not __fish_seen_subcommand_from report" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand router; and not __fish_seen_subcommand_from report" -f -a "report" -d 'What the rules would have chosen, and what it would have cost.'
complete -c hive -n "__fish_hive_using_subcommand router; and __fish_seen_subcommand_from report" -l by -d 'What a row is: a rule, a role, a project or a session.' -r -f -a "rule\t''
role\t''
project\t''
session\t''"
complete -c hive -n "__fish_hive_using_subcommand router; and __fish_seen_subcommand_from report" -l project -d 'Narrows to these projects, by their ids split at commas.' -r
complete -c hive -n "__fish_hive_using_subcommand router; and __fish_seen_subcommand_from report" -l run -d 'Narrows to this run, by its id.' -r
complete -c hive -n "__fish_hive_using_subcommand router; and __fish_seen_subcommand_from report" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand router; and __fish_seen_subcommand_from report" -l json -d 'Prints each session as the daemon gave it, one to a line.'
complete -c hive -n "__fish_hive_using_subcommand detect" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand detect" -l all -d 'Lists the findings of every detector, the ones that are off as well.'
complete -c hive -n "__fish_hive_using_subcommand check" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand check" -l json -d 'Prints the report as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand db" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand completions" -s h -l help -d 'Shows the help of the command.'
