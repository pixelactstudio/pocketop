# The moving picture at the top of the README. Run it with `scripts/readme-demo/record.sh`.
# The keys are those of docs/tui.md.
Output demo.gif

Set Shell "bash"
Set FontSize 16
Set Width 1120
Set Height 680
Set Padding 12
Set Framerate 10
Set TypingSpeed 0

# Until the live graphs have something to show.
Hide
Type "POCKETOP_SOCKET=/tmp/demo.sock /demo"
Enter
Sleep 80s
Show

# Overview
Sleep 5s
# Processes, then as a tree
Type "2"
Sleep 3s
Type "t"
Sleep 2s
Type "t"
# History: a whole day, then back in time
Type "6"
Sleep 1s
Type "-"
Sleep 500ms
Type "-"
Sleep 2s
Left 15
Sleep 1s
Left 15
Sleep 2s
# Alerts
Type "7"
Sleep 3s
Type "1"
Sleep 3s
