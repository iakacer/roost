Microsoft.Windows.Console.ConPTY 1.25.261109001 (NuGet, MIT license).
Windows' own ConPTY drops replies it doesn't know (Claude's OSC 7501 status query);
this newer build passes them through. portable-pty loads conpty.dll from the app folder.
