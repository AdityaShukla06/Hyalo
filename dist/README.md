# dist

`scripts\package.ps1` puts the release here:

| File | What it is |
|---|---|
| `hyalo.exe` | The whole program in one file. This is the one to give to people. |
| `extras\hyaloctl.exe` | The console program for scripts, on its own. `hyalo.exe` already has it inside. |
| `extras\hyalo-<version>-portable.zip` | Both programs and the licences, to use without installing. |
| `extras\SHA256SUMS.txt` | The checksums of the three. |

Programs are not kept in git. They are attached to the [releases](https://github.com/AdityaShukla06/Hyalo/releases), where the updater looks for `hyalo.exe`.
