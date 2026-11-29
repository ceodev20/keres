# CLI — backups and saved files

## Workspace backups

```bash
keres backup workspace --output workspace.kbackup
keres backup workspace --profiles "Client A","Client B" \
  --no-agents --no-tasks --include-recordings --encrypt
keres backup restore workspace.kbackup [--as "Client A"] \
  [--only profile:abc,tasks] [--exclude enterprise] [--replace]
keres backup inspect workspace.kbackup
keres backup verify workspace.kbackup
keres backup history
keres backup list --dir ~/Backups
```

Encrypted backups read the password from `KERES_BACKUP_PASSWORD` or a hidden
prompt. The password is never logged and never stored by Keres.

## Single profile

```bash
keres backup create --profile "Client A" --output client-a.kprofile
keres profile export "Client A" --output client-a.kprofile --include-logins
keres profile import client-a.kprofile --as "Client A"
```

`--include-logins` stores the encrypted session vault inside the `.kprofile`;
run `keres profile inject-logins` after launch to restore it.

## Free and anonymous limits

Free and anonymous accounts may create **3 local backups per install** (counted
across the install lifetime, not just retained files). This closes the
"back up three profiles, delete them, create three more" loophole. Cloud
backups require Pro and are uploaded manually from the Desktop Backups page.
Pro has unlimited local backups.

Restore, inspect, verify, history, and list are not capped.

## Saved files

Saved files live in the AI workspace. The CLI manages the same tree through the
Desktop's files IPC; use the Desktop Files page for the full browser UI.
Names that already exist are auto-versioned (`report (1).pdf`) on upload, copy,
move, agent writes, and rename. Nothing is silently overwritten.
