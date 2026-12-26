# Orbit Actions for AI agents

Orbit Actions is a radial menu for Windows. Create and change its menus, items, actions, shortcuts, themes and settings only through the API in `orbit-actions.exe`, which stands next to this file. Do not edit `menus.json` or `config.json` by hand: the API checks every change, applies it at once and can undo it.

## Without setup

Run the tools from a shell. Arguments are JSON, the path of a UTF-8 file with JSON, or `-` for standard input. In PowerShell pipe the output, otherwise it is not shown, and use a file for JSON with non-English letters, because Windows PowerShell damages them in a pipe:

```powershell
& ".\orbit-actions.exe" help | Out-String
& ".\orbit-actions.exe" call list_menus | Out-String
'{"topic":"menus"}' | & ".\orbit-actions.exe" call get_reference - | Out-String
& ".\orbit-actions.exe" call create_menu menu.json | Out-String
& ".\orbit-actions.exe" call preview_menu preview.json --out preview.png | Out-String
```

`help` lists all tools. Before the first `create_menu` read `get_reference` with the topics `menus` and `actions`. Find icons with `search_icons` and programs with `list_apps`, and look at the result with `preview_menu`: `--out` saves the PNG picture to a file, without it the picture is printed as base64.

Ask the user before you delete or replace menus that you did not create.

## As an MCP server

The command is `orbit-actions.exe` with the argument `mcp`. If the user wants the tools in every session, register it with the full path to the exe, then start a new session:

```
claude mcp add --scope user orbit-actions "--" "C:\path\to\orbit-actions.exe" mcp
codex mcp add orbit-actions "--" "C:\path\to\orbit-actions.exe" mcp
```
