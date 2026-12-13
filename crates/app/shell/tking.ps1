# tking shell integration for Windows PowerShell 5.1 and PowerShell 7.
#
# Marks each prompt for tking: the previous command's exit code
# (OSC 133;D), the working directory (OSC 9;9), the prompt start (133;A),
# the input start (133;B) and the command output start (133;C).
#
# The marks are written from a wrapper around PSConsoleHostReadLine, not
# returned with the prompt text. Windows PowerShell writes the escape
# sequences of a prompt string *before* it clears the screen and prints the
# prompt text, so marks in the prompt string are erased on the first prompt
# of a session and land at column 0 instead of the input position. The
# read-line wrapper runs after the prompt has been drawn and its cursor
# stands where the user types, which is exactly where the marks belong.
#
# Keep this file 5.1-compatible: no `e escape, no ternary, no `??`.

if ($env:TKING_SHELL_INTEGRATION -eq '1') { return }
$env:TKING_SHELL_INTEGRATION = '1'

$global:__tking_esc = [char]27
$global:__tking_bel = [char]7
$global:__tking_last_history = -1
$global:__tking_prompt = $function:prompt

function global:__tking_mark {
    param([string]$Payload)
    return "$($global:__tking_esc)]$Payload$($global:__tking_bel)"
}

# Exit code of the command that just finished. A PowerShell error and a
# native exit code both count as failures.
function global:__tking_exit_code {
    if ($?) { return 0 }
    $entry = Get-History -Count 1
    if ($null -ne $entry -and $null -ne $Error[0] -and
        $Error[0].InvocationInfo.HistoryId -eq $entry.Id) {
        return 1
    }
    return $global:LASTEXITCODE
}

# PSReadLine hands the line back through PSConsoleHostReadLine; wrapping it
# once puts the marks where the prompt has already been drawn.
function global:__tking_install_readline {
    if ($global:__tking_readline_installed) { return }
    $original = $function:PSConsoleHostReadLine
    # Not loaded yet: try again on the next prompt.
    if ($null -eq $original) { return }
    $global:__tking_readline_installed = $true
    $global:__tking_readline = $original
    function global:PSConsoleHostReadLine {
        if ($null -ne $global:__tking_marks) {
            [Console]::Write($global:__tking_marks + (__tking_mark '133;B'))
            $global:__tking_marks = $null
        }
        $line = & $global:__tking_readline
        [Console]::Write((__tking_mark '133;C'))
        return $line
    }
}

function global:prompt {
    $code = __tking_exit_code
    $entry = Get-History -Count 1
    $marks = ''

    # The first prompt of a session closes no command.
    if ($global:__tking_last_history -ne -1) {
        if ($null -ne $entry -and $entry.Id -eq $global:__tking_last_history) {
            $marks += __tking_mark '133;D'
        } else {
            $marks += __tking_mark "133;D;$code"
        }
    }

    $loc = $executionContext.SessionState.Path.CurrentLocation.Path
    $marks += __tking_mark "9;9;`"$loc`""
    $marks += __tking_mark '133;A'
    $global:__tking_marks = $marks
    if ($null -ne $entry) { $global:__tking_last_history = $entry.Id }

    __tking_install_readline
    # Without PSReadLine the marks have to go out with the prompt itself.
    if ($null -eq $global:__tking_readline) {
        [Console]::Write($marks)
        $global:__tking_marks = $null
    }

    return & $global:__tking_prompt
}
