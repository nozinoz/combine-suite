# Setting up the X1 Carbon as the Harvesta test machine

The laptop already has Traktor Pro 4, the Xone:DB2 driver and the Kontrol X1 MK1 driver, and it is where the hardware and the 3-hour test live.

You control it from the **mini PC**: the Claude app there opens a Code session on the laptop over SSH. Code is shared through the private repo https://github.com/nozinoz/harvesta.

## 1. Before anything else (at the laptop)
- **Make a restore point:** Start → "Create a restore point" → Create. Do this again before any driver change.
- **Keep it awake during runs.** In Settings → System → Power, set "When plugged in, put my device to sleep after" to Never. Leave the lid open, or set the lid action to "Do nothing" when plugged in.
- **Don't run builds or tests during a set.** The development tools don't touch Traktor or its drivers.

## 2. Turn on the SSH server (at the laptop, about 5 minutes)
Open **PowerShell as administrator** and run:
```powershell
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
Set-Service sshd -StartupType Automatic
Start-Service sshd
# Optional: make PowerShell the default shell for SSH logins
New-ItemProperty -Path "HKLM:\SOFTWARE\OpenSSH" -Name DefaultShell -Value "C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe" -PropertyType String -Force
hostname   # note this name for step 4
```
Windows adds the firewall rule automatically. SSH should only be reachable on your home (Private) network; check that the laptop's Wi-Fi is set to Private.

## 3. Let the mini PC sign in with its key (no password)
1. **On the mini PC,** show its public key:
   ```
   type %USERPROFILE%\.ssh\id_ed25519.pub
   ```
   It's a single line starting with `ssh-ed25519`.
2. **On the laptop,** in the same administrator PowerShell, paste that line where shown. Your account is an administrator, so Windows reads keys from this file:
   ```powershell
   Add-Content -Path C:\ProgramData\ssh\administrators_authorized_keys -Value "PASTE-THE-ssh-ed25519-LINE-HERE"
   icacls C:\ProgramData\ssh\administrators_authorized_keys /inheritance:r /grant "Administrators:F" /grant "SYSTEM:F"
   ```
3. **On the mini PC,** test it. It should print the laptop's name without asking for a password:
   ```
   ssh <your-windows-username>@<laptop-hostname> hostname
   ```

**Optional, for access away from home:** install Tailscale (tailscale.com) on both machines and sign in to the same account. Then use the laptop's Tailscale name instead of its hostname. No router changes are needed.

## 4. Install the dev tools and get the code (at the laptop, about 15 minutes; done over SSH on 4 Nov)
1. **Git for Windows** from git-scm.com, with the default options.
2. **Rust** from rustup.rs, then pick the same toolchain as the mini PC:
   ```
   rustup default stable-x86_64-pc-windows-gnu
   ```
3. **MinGW (WinLibs)**, which the GNU toolchain needs for `dlltool`. Use the same package as the mini PC:
   ```
   winget install --id BrechtSanders.WinLibs.POSIX.MSVCRT -e --source winget
   ```
   Then restart the SSH service (`Restart-Service sshd`) so SSH sessions see the new PATH.
4. **Get the code** at the same path as on the mini PC.
   - **Done on 4 Nov.** The laptop uses a **deploy key**, `~/.ssh/harvesta_deploy`. It's registered on GitHub with read-write access to `nozinoz/harvesta` only, so no GitHub login is stored on the laptop.
   - `~/.ssh/config` maps `github.com` to that key.
   - To redo it from scratch:
     ```
     git clone git@github.com:nozinoz/harvesta.git C:\Claude\ArtCraft\Harvesta
     git -C C:\Claude\ArtCraft\Harvesta config core.autocrlf false
     ```
   - To revoke the key: on GitHub, open repo Settings → Deploy keys and delete "Carbon-Nos laptop".

## 5. Connect from the mini PC
- In the Claude app on the mini PC, add an SSH connection to `<your-windows-username>@<laptop-hostname>`, then open a Code session in `C:\Claude\ArtCraft\Harvesta`.
- If the app says Claude Code needs installing on the laptop, allow it or run the install command it shows.
- Claude's memory notes and the plan are in `reference/handoff/`. The first session on the laptop copies the memory notes into its own memory folder.
- First prompt:

  > Continue Harvesta from reference/handoff/plan.md and the notes in reference/handoff/claude-memory (copy them into your memory folder first). You're on the laptop over SSH: Traktor Pro 4, the Xone:DB2 driver and the X1 MK1 driver are installed. Start read-only: list connected USB/audio devices and their drivers, record the Traktor version and settings, and tell me what you find before installing anything.

## Running tests on the laptop
Programs started over SSH have no desktop: no window, and possibly no audio to the DB2. Use `tools\laptop-run.ps1` instead. It launches the app in your signed-in desktop session, through a scheduled task, and records each run under `runs\`:
- `stdout.log` and `stderr.log`
- `stats.csv`: CPU and memory every 10 s
- the exit code

```powershell
.\tools\laptop-run.ps1 start -App harvesta -Build     # build, then launch Harvesta
.\tools\laptop-run.ps1 status                         # running? latest CPU/memory, recent errors
.\tools\laptop-run.ps1 stop                           # close it as if you clicked X
.\tools\laptop-run.ps1 start -App traktor -Minutes 180 # Traktor for 3 hours, then close
.\tools\laptop-run.ps1 list
```
The laptop must be signed in to the same account the SSH session uses. A locked screen is fine.

**Don't use Remote Desktop for testing.** It takes over the laptop's audio and locks its screen.

## What the first laptop session will do (read-only)
- **Devices and drivers:** run `pnputil /enum-devices /connected` and list the audio devices. This shows which driver owns each X1 and how many USB channels the DB2 exposes.
- **Your real Traktor setup: done 4 Nov, from the mini PC.** You play **Traktor 3.11.1**, with its live settings as the reference (A+C / B+D). Both settings files are copied, and their facts are in `reference/baseline/laptop/traktor-setup.md`. The DB2 channel check was done on the laptop the same day: 8 channels, reachable only through ASIO.
- **Build and test:** run `cargo test`, then start Harvesta once with `laptop-run.ps1` to check it opens on the laptop screen.
- **Then the capture plan** in `reference/parity/x1mk1-usb.md`. USBPcap, Wireshark and API Monitor are each installed only after you say yes.
