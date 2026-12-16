
using namespace System.Management.Automation
using namespace System.Management.Automation.Language

Register-ArgumentCompleter -Native -CommandName 'hive' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)

    $commandElements = $commandAst.CommandElements
    $command = @(
        'hive'
        for ($i = 1; $i -lt $commandElements.Count; $i++) {
            $element = $commandElements[$i]
            if ($element -isnot [StringConstantExpressionAst] -or
                $element.StringConstantType -ne [StringConstantType]::BareWord -or
                $element.Value.StartsWith('-') -or
                $element.Value -eq $wordToComplete) {
                break
        }
        $element.Value
    }) -join ';'

    $completions = @(switch ($command) {
        'hive' {
            [CompletionResult]::new('status', 'status', [CompletionResultType]::ParameterValue, 'What needs you, what runs, the limits and today''s spend.')
            [CompletionResult]::new('inbox', 'inbox', [CompletionResultType]::ParameterValue, 'What needs you, as a numbered list.')
            [CompletionResult]::new('runs', 'runs', [CompletionResultType]::ParameterValue, 'The runs, newest first, with their time, cost and state.')
            [CompletionResult]::new('tree', 'tree', [CompletionResultType]::ParameterValue, 'One run as a tree of cards, with their durations and cost.')
            [CompletionResult]::new('sessions', 'sessions', [CompletionResultType]::ParameterValue, 'The sessions, newest first, with their state and placement.')
            [CompletionResult]::new('events', 'events', [CompletionResultType]::ParameterValue, 'The log of events, and with --follow each one as it comes.')
            [CompletionResult]::new('cost', 'cost', [CompletionResultType]::ParameterValue, 'What the requests cost, by tier, role, project, account or day.')
            [CompletionResult]::new('accounts', 'accounts', [CompletionResultType]::ParameterValue, 'The accounts in their order, with the observed limits.')
            [CompletionResult]::new('cache', 'cache', [CompletionResultType]::ParameterValue, 'Sessions about to go cold, and what a cold start would cost.')
            [CompletionResult]::new('daemon', 'daemon', [CompletionResultType]::ParameterValue, 'Runs the daemon of the home, or starts, stops or asks it.')
            [CompletionResult]::new('tui', 'tui', [CompletionResultType]::ParameterValue, 'The terminal cockpit.')
            [CompletionResult]::new('open', 'open', [CompletionResultType]::ParameterValue, 'Opens the web UI in the browser.')
            [CompletionResult]::new('router', 'router', [CompletionResultType]::ParameterValue, 'The router in shadow mode, and its report.')
            [CompletionResult]::new('detect', 'detect', [CompletionResultType]::ParameterValue, 'The findings of the analyser.')
            [CompletionResult]::new('check', 'check', [CompletionResultType]::ParameterValue, 'Checks the definitions of the home and of a repository.')
            [CompletionResult]::new('db', 'db', [CompletionResultType]::ParameterValue, 'The event store: its backup and its checks.')
            [CompletionResult]::new('completions', 'completions', [CompletionResultType]::ParameterValue, 'Completions of the commands, for bash, zsh, fish or PowerShell.')
            break
        }
        'hive;status' {
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            break
        }
        'hive;inbox' {
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            break
        }
        'hive;runs' {
            [CompletionResult]::new('--limit', '--limit', [CompletionResultType]::ParameterName, 'Shows at most this many, 100 where it is not given.')
            [CompletionResult]::new('--next', '--next', [CompletionResultType]::ParameterName, 'Shows the page that the page before named.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--ended', '--ended', [CompletionResultType]::ParameterName, 'Shows the runs that have ended.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            [CompletionResult]::new('--live', '--live', [CompletionResultType]::ParameterName, 'Shows the runs that have not ended.')
            break
        }
        'hive;tree' {
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            [CompletionResult]::new('--mermaid', '--mermaid', [CompletionResultType]::ParameterName, 'Prints the tree as Mermaid text, for a ticket.')
            break
        }
        'hive;sessions' {
            [CompletionResult]::new('--run', '--run', [CompletionResultType]::ParameterName, 'Shows the sessions of one run, by its id or its name.')
            [CompletionResult]::new('--state', '--state', [CompletionResultType]::ParameterName, 'Shows the sessions in these states, split at commas.')
            [CompletionResult]::new('--limit', '--limit', [CompletionResultType]::ParameterName, 'Shows at most this many, 100 where it is not given.')
            [CompletionResult]::new('--next', '--next', [CompletionResultType]::ParameterName, 'Shows the page that the page before named.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--needs-you', '--needs-you', [CompletionResultType]::ParameterName, 'Shows the sessions that wait for the person.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            break
        }
        'hive;events' {
            [CompletionResult]::new('--after', '--after', [CompletionResultType]::ParameterName, 'Starts after this cursor: from the start, or the newest with --follow.')
            [CompletionResult]::new('--run', '--run', [CompletionResultType]::ParameterName, 'Shows the events of one run, by its id or its name.')
            [CompletionResult]::new('--session', '--session', [CompletionResultType]::ParameterName, 'Shows the events of one session.')
            [CompletionResult]::new('--kind', '--kind', [CompletionResultType]::ParameterName, 'Shows the events of these kinds or families, split at commas.')
            [CompletionResult]::new('--limit', '--limit', [CompletionResultType]::ParameterName, 'Shows at most this many, 100 where it is not given.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            [CompletionResult]::new('--follow', '--follow', [CompletionResultType]::ParameterName, 'Prints each event as it comes, until it is stopped.')
            break
        }
        'hive;cost' {
            [CompletionResult]::new('--by', '--by', [CompletionResultType]::ParameterName, 'Groups by these keys, split at commas, in their order.')
            [CompletionResult]::new('--from', '--from', [CompletionResultType]::ParameterName, 'Counts from this day on, in the zone of the installation.')
            [CompletionResult]::new('--to', '--to', [CompletionResultType]::ParameterName, 'Counts up to this day, included.')
            [CompletionResult]::new('--run', '--run', [CompletionResultType]::ParameterName, 'Counts one run, by its id or its name.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            [CompletionResult]::new('--today', '--today', [CompletionResultType]::ParameterName, 'Counts today alone.')
            break
        }
        'hive;accounts' {
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            break
        }
        'hive;cache' {
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            break
        }
        'hive;daemon' {
            [CompletionResult]::new('--home', '--home', [CompletionResultType]::ParameterName, 'The home, in place of HIVE_HOME.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--until-stdin-ends', '--until-stdin-ends', [CompletionResultType]::ParameterName, 'Stops when the standard input ends.')
            [CompletionResult]::new('--detached', '--detached', [CompletionResultType]::ParameterName, 'Writes to the logs of the home and holds no console.')
            [CompletionResult]::new('--dev', '--dev', [CompletionResultType]::ParameterName, 'Admits the dev server of the web UI, or the origin named after it.')
            break
        }
        'hive;tui' {
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id; else to those chosen last.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            break
        }
        'hive;open' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--print', '--print', [CompletionResultType]::ParameterName, 'Prints the address with its code, and starts no browser.')
            break
        }
        'hive;router' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('report', 'report', [CompletionResultType]::ParameterValue, 'What the rules would have chosen, and what it would have cost.')
            break
        }
        'hive;router;report' {
            [CompletionResult]::new('--by', '--by', [CompletionResultType]::ParameterName, 'What a row is: a rule, a role, a project or a session.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by their ids split at commas.')
            [CompletionResult]::new('--run', '--run', [CompletionResultType]::ParameterName, 'Narrows to this run, by its id.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints each session as the daemon gave it, one to a line.')
            break
        }
        'hive;detect' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--all', '--all', [CompletionResultType]::ParameterName, 'Lists the findings of every detector, the ones that are off as well.')
            break
        }
        'hive;check' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the report as one line of JSON.')
            break
        }
        'hive;db' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            break
        }
        'hive;completions' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            break
        }
    })

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}
