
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
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'Lists what the daemon holds: today''s, and older.')
            [CompletionResult]::new('pick', 'pick', [CompletionResultType]::ParameterValue, 'Picks one of two: the first, or the second.')
            [CompletionResult]::new('passed-on', 'passed-on', [CompletionResultType]::ParameterValue, 'Reads its own words, which the engine passes on.')
            [CompletionResult]::new('group', 'group', [CompletionResultType]::ParameterValue, 'Groups two commands.')
            break
        }
        'hive;list' {
            [CompletionResult]::new('--limit', '--limit', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--state', '--state', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--order', '--order', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--since', '--since', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--after', '--after', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--next', '--next', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--session', '--session', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--agent', '--agent', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--note', '--note', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--run', '--run', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--loud', '--loud', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            [CompletionResult]::new('--tree', '--tree', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            break
        }
        'hive;pick' {
            [CompletionResult]::new('--into', '--into', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            break
        }
        'hive;passed-on' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--until-done', '--until-done', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            break
        }
        'hive;group' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('report', 'report', [CompletionResultType]::ParameterValue, 'The report of the group.')
            [CompletionResult]::new('inner-group', 'inner-group', [CompletionResultType]::ParameterValue, 'A group in a group.')
            break
        }
        'hive;group;report' {
            [CompletionResult]::new('--by', '--by', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            [CompletionResult]::new('--project', '--project', [CompletionResultType]::ParameterName, 'Narrows to these projects, by path or id, a parent with its subtree.')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Prints the answers of the API as one line of JSON.')
            break
        }
        'hive;group;inner-group' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('leaf', 'leaf', [CompletionResultType]::ParameterValue, 'A command two groups deep.')
            break
        }
        'hive;group;inner-group;leaf' {
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Shows the help of the command.')
            [CompletionResult]::new('--all', '--all', [CompletionResultType]::ParameterName, 'A word of the fixed table: it says what it is.')
            break
        }
    })

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}
