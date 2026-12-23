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

complete -c hive -n "__fish_hive_needs_command" -f -a "list" -d 'Lists what the daemon holds: today\'s, and older.'
complete -c hive -n "__fish_hive_needs_command" -f -a "pick" -d 'Picks one of two: the first, or the second.'
complete -c hive -n "__fish_hive_needs_command" -f -a "passed-on" -d 'Reads its own words, which the engine passes on.'
complete -c hive -n "__fish_hive_needs_command" -f -a "group" -d 'Groups two commands.'
complete -c hive -n "__fish_hive_using_subcommand list" -l limit -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l state -d 'A word of the fixed table: it says what it is.' -r -f -a "live\t''
ended\t''"
complete -c hive -n "__fish_hive_using_subcommand list" -l order -d 'A word of the fixed table: it says what it is.' -r -f -a "new\t''
old\t''"
complete -c hive -n "__fish_hive_using_subcommand list" -l since -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l after -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l next -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l session -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l agent -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l note -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l run -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand list" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand list" -l loud -d 'A word of the fixed table: it says what it is.'
complete -c hive -n "__fish_hive_using_subcommand list" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand list" -l tree -d 'A word of the fixed table: it says what it is.'
complete -c hive -n "__fish_hive_using_subcommand pick" -l into -d 'A word of the fixed table: it says what it is.' -r
complete -c hive -n "__fish_hive_using_subcommand pick" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand passed-on" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand passed-on" -l until-done -d 'A word of the fixed table: it says what it is.'
complete -c hive -n "__fish_hive_using_subcommand group; and not __fish_seen_subcommand_from report inner-group" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand group; and not __fish_seen_subcommand_from report inner-group" -f -a "report" -d 'The report of the group.'
complete -c hive -n "__fish_hive_using_subcommand group; and not __fish_seen_subcommand_from report inner-group" -f -a "inner-group" -d 'A group in a group.'
complete -c hive -n "__fish_hive_using_subcommand group; and __fish_seen_subcommand_from report" -l by -d 'A word of the fixed table: it says what it is.' -r -f -a "rule\t''
role\t''"
complete -c hive -n "__fish_hive_using_subcommand group; and __fish_seen_subcommand_from report" -l project -d 'Narrows to these projects, by path or id, a parent with its subtree.' -r
complete -c hive -n "__fish_hive_using_subcommand group; and __fish_seen_subcommand_from report" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand group; and __fish_seen_subcommand_from report" -l json -d 'Prints the answers of the API as one line of JSON.'
complete -c hive -n "__fish_hive_using_subcommand group; and __fish_seen_subcommand_from inner-group" -s h -l help -d 'Shows the help of the command.'
complete -c hive -n "__fish_hive_using_subcommand group; and __fish_seen_subcommand_from inner-group" -f -a "leaf" -d 'A command two groups deep.'
