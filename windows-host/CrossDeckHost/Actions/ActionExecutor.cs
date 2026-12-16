using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using CrossDeckHost.Server;
using Windows.Media.Control;

namespace CrossDeckHost.Actions;

public class ActionExecutor
{
    public async Task<(bool Success, string? Error)> ExecuteAsync(ProfileStore.ActionModel action)
    {
        try
        {
            switch (action.Type)
            {
                case "hotkey":
                    return ExecuteHotkey(action.Keys);
                case "mouse_click":
                    return ExecuteMouseClick(action.MouseX, action.MouseY, action.MouseButton);
                case "launch_app":
                    return ExecuteLaunchApp(action.Path);
                case "media_control":
                    return await ExecuteMediaControlAsync(action.MediaCommand);
                case "open_url":
                    return ExecuteOpenUrl(action.Url);
                case "run_command":
                    return ExecuteRunCommand(action.Command);
                case "text_snippet":
                    return ExecuteTextSnippet(action.Text);
                case "multi_action":
                case "macro":
                    return await ExecuteMultiActionAsync(action);
                case "dial":
                    return (true, null); // dial actions only execute via dial_adjust, ignore tap/press
                case "open_folder":
                    return (true, null); // folder navigation is client-side only, nothing to run on the PC
                default:
                    return (false, $"Unknown action type '{action.Type}'");
            }
        }
        catch (Exception ex)
        {
            return (false, ex.Message);
        }
    }

    private async Task<(bool Success, string? Error)> ExecuteMultiActionAsync(ProfileStore.ActionModel action)
    {
        if (action.Actions == null || action.Actions.Count == 0)
            return (false, "multi_action has no sub-actions");

        double speed = action.Type == "macro" && action.MacroSpeed is > 0 ? action.MacroSpeed.Value : 1.0;

        for (int i = 0; i < action.Actions.Count; i++)
        {
            var subAction = action.Actions[i];
            var (success, error) = await ExecuteAsync(subAction);
            if (!success)
            {
                return (false, $"Action {i + 1} ({subAction.Type}) failed: {error}");
            }

            if (action.Delays != null && i < action.Delays.Count)
            {
                int delayMs = speed == 1.0 ? action.Delays[i] : (int)(action.Delays[i] / speed);
                if (delayMs > 0)
                {
                    await Task.Delay(delayMs);
                }
            }
        }

        return (true, null);
    }

    private (bool, string?) ExecuteHotkey(List<string>? keyNames)
    {
        if (keyNames is null || keyNames.Count == 0)
            return (false, "hotkey action has no keys");

        var vks = new List<ushort>();
        foreach (var name in keyNames)
        {
            if (!VirtualKey.TryGetCode(name, out var vk))
                return (false, $"Unknown key name '{name}'");
            vks.Add(vk);
        }

        // Press all keys down in order, then release in reverse order (standard combo behavior).
        var downs = vks.Select(vk => KeyInput(vk, keyUp: false)).ToArray();
        var ups = ((IEnumerable<ushort>)vks).Reverse().Select(vk => KeyInput(vk, keyUp: true)).ToArray();

        var sentDown = SendInput((uint)downs.Length, downs, Marshal.SizeOf(typeof(INPUT)));
        if (sentDown != downs.Length)
            return (false, $"SendInput only sent {sentDown}/{downs.Length} key-down inputs (Win32 error {Marshal.GetLastWin32Error()}, foreground: {DescribeForegroundWindow()})");

        // Media/volume keys are picked up by a low-level hook that some apps debounce — a down+up
        // pair batched into the same instant can get coalesced and silently dropped. A short real
        // gap between them fixes the intermittent "media control doesn't work" reports. 15ms
        // wasn't always enough for slower/higher-latency hooks (e.g. some Electron apps); 40ms
        // gives real headroom while still being imperceptible as a button-press delay.
        if (vks.Any(VirtualKey.IsExtended))
            Thread.Sleep(40);

        var sentUp = SendInput((uint)ups.Length, ups, Marshal.SizeOf(typeof(INPUT)));
        if (sentUp != ups.Length)
            return (false, $"SendInput only sent {sentUp}/{ups.Length} key-up inputs (Win32 error {Marshal.GetLastWin32Error()}, foreground: {DescribeForegroundWindow()})");

        return (true, null);
    }

    private (bool, string?) ExecuteMouseClick(int? x, int? y, string? button)
    {
        if (x is null || y is null || string.IsNullOrEmpty(button))
            return (false, "mouse_click action is missing coordinates or button");

        SetCursorPos(x.Value, y.Value);

        uint down = button == "right" ? MOUSEEVENTF_RIGHTDOWN : MOUSEEVENTF_LEFTDOWN;
        uint up = button == "right" ? MOUSEEVENTF_RIGHTUP : MOUSEEVENTF_LEFTUP;

        var inputs = new[]
        {
            new INPUT { type = INPUT_MOUSE, U = new InputUnion { mi = new MOUSEINPUT { dwFlags = down } } },
            new INPUT { type = INPUT_MOUSE, U = new InputUnion { mi = new MOUSEINPUT { dwFlags = up } } }
        };
        var sent = SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(INPUT)));
        if (sent != inputs.Length)
            return (false, $"SendInput only sent {sent}/{inputs.Length} mouse inputs (Win32 error {Marshal.GetLastWin32Error()})");

        return (true, null);
    }

    /// <summary>
    /// Foreground process name at failure time, plus whether it's likely running elevated (we can't
    /// open its token from a non-elevated process, so ACCESS_DENIED there is itself the tell). Lets
    /// a UIPI-blocked SendInput ("elevated window stole focus") be confirmed from the error toast
    /// instead of needing someone to catch the PC screen at the exact moment it happens.
    /// </summary>
    private static string DescribeForegroundWindow()
    {
        try
        {
            var hWnd = GetForegroundWindow();
            if (hWnd == IntPtr.Zero)
                return "none";

            GetWindowThreadProcessId(hWnd, out var pid);
            using var proc = Process.GetProcessById((int)pid);

            bool likelyElevated;
            try
            {
                _ = proc.Handle; // throws Win32Exception (ACCESS_DENIED) if the process outranks us
                likelyElevated = false;
            }
            catch
            {
                likelyElevated = true;
            }

            return likelyElevated ? $"{proc.ProcessName}.exe (likely elevated — UIPI would block SendInput)" : $"{proc.ProcessName}.exe";
        }
        catch (Exception ex)
        {
            return $"unknown ({ex.Message})";
        }
    }

    private (bool, string?) ExecuteLaunchApp(string? path)
    {
        if (string.IsNullOrWhiteSpace(path))
            return (false, "launch_app action has no path");

        string trimmed = path.Trim();

        if (trimmed.StartsWith("uwp:", StringComparison.OrdinalIgnoreCase))
        {
            var appRef = trimmed.Substring(4);
            try
            {
                Process.Start(new ProcessStartInfo("explorer.exe", $"shell:AppsFolder\\{appRef}") { UseShellExecute = true });
                return (true, null);
            }
            catch (Exception ex)
            {
                return (false, $"Failed to launch UWP app '{appRef}': {ex.Message}");
            }
        }

        string exe = trimmed;
        string args = "";

        if (File.Exists(exe))
        {
            // The entire path exists as a file, run it directly without splitting on space
        }
        else if (exe.StartsWith("\""))
        {
            int nextQuote = exe.IndexOf("\"", 1);
            if (nextQuote > 0)
            {
                args = exe.Substring(nextQuote + 1).Trim();
                exe = exe.Substring(1, nextQuote - 1);
            }
        }
        else
        {
            // Check if any space-separated prefix exists as a file
            int searchStart = 0;
            bool foundFile = false;
            while (true)
            {
                int spaceIndex = exe.IndexOf(' ', searchStart);
                if (spaceIndex < 0) break;

                string prefix = exe.Substring(0, spaceIndex);
                if (File.Exists(prefix))
                {
                    args = exe.Substring(spaceIndex + 1).Trim();
                    exe = prefix;
                    foundFile = true;
                    break;
                }
                searchStart = spaceIndex + 1;
            }

            if (!foundFile)
            {
                // Fallback to original behavior: split on first space
                int firstSpace = exe.IndexOf(" ");
                if (firstSpace > 0)
                {
                    args = exe.Substring(firstSpace + 1).Trim();
                    exe = exe.Substring(0, firstSpace);
                }
            }
        }

        // explorer.exe is always running as the shell — TryFocusExistingWindow would match its
        // desktop ("Program Manager") window and silently no-op instead of opening a new window.
        string focusTarget = exe.EndsWith(".lnk", StringComparison.OrdinalIgnoreCase) && File.Exists(exe)
            ? (ResolveShortcutTarget(exe) ?? exe)
            : exe;
        bool isExplorer = string.Equals(Path.GetFileNameWithoutExtension(focusTarget), "explorer", StringComparison.OrdinalIgnoreCase);
        if (!isExplorer && TryFocusExistingWindow(focusTarget))
            return (true, null);

        var proc = Process.Start(new ProcessStartInfo(exe, args) { UseShellExecute = true });
        if (proc != null) WaitAndFocusNewWindow(proc);
        return (true, null);
    }

    // A freshly-launched process has no foreground token, so Windows won't focus its window on
    // its own — wait briefly for it to appear, then force it forward like an existing-window
    // focus does. Gives up after ~3s so a slow-starting app doesn't stall the button press.
    private static void WaitAndFocusNewWindow(Process proc)
    {
        for (int i = 0; i < 20; i++)
        {
            try
            {
                proc.Refresh();
                if (proc.HasExited) return;
                if (proc.MainWindowHandle != IntPtr.Zero)
                {
                    ForceForegroundWindow(proc.MainWindowHandle);
                    return;
                }
            }
            catch { return; }
            System.Threading.Thread.Sleep(150);
        }
    }

    /// <summary>
    /// If a process matching this exe's name (without extension) is already running with a
    /// visible main window, brings it to front instead of starting a new instance — like clicking
    /// its taskbar icon rather than double-clicking a fresh shortcut. ponytail: exe-name matching
    /// misidentifies launcher-stub apps (e.g. Chrome/Electron processes whose name differs from
    /// the launcher exe) — acceptable v1 ceiling; falls through to a normal launch either way.
    /// </summary>
    private static bool TryFocusExistingWindow(string exePath)
    {
        var candidates = FindProcessesByExePath(exePath);
        foreach (var proc in candidates)
        {
            IntPtr hWnd = FindWindowForProcess(proc);
            if (hWnd == IntPtr.Zero) continue;

            if (IsIconic(hWnd))
                ShowWindow(hWnd, SW_RESTORE);

            ForceForegroundWindow(hWnd);
            return true;
        }
        return false;
    }

    /// <summary>Restore-if-minimized + bring to front. Used by the running-apps switcher.</summary>
    internal static void FocusWindow(IntPtr hWnd)
    {
        if (IsIconic(hWnd))
            ShowWindow(hWnd, SW_RESTORE);
        ForceForegroundWindow(hWnd);
    }

    private static List<Process> FindProcessesByExePath(string exePath)
    {
        var result = new List<Process>();
        string processName = "";
        try
        {
            processName = Path.GetFileNameWithoutExtension(exePath);
        }
        catch { }

        if (string.IsNullOrEmpty(processName)) return result;

        string fullTarget = "";
        try
        {
            if (File.Exists(exePath))
            {
                fullTarget = Path.GetFullPath(exePath);
            }
        }
        catch { }

        foreach (var proc in Process.GetProcesses())
        {
            try
            {
                // 1. Safe process name match
                if (string.Equals(proc.ProcessName, processName, StringComparison.OrdinalIgnoreCase))
                {
                    result.Add(proc);
                    continue;
                }

                // 2. Safe alias match
                if (string.Equals(processName, "calc", StringComparison.OrdinalIgnoreCase) &&
                    (string.Equals(proc.ProcessName, "CalculatorApp", StringComparison.OrdinalIgnoreCase) ||
                     string.Equals(proc.ProcessName, "Calculator", StringComparison.OrdinalIgnoreCase)))
                {
                    result.Add(proc);
                    continue;
                }

                // wt.exe is a launcher stub that hands off to the real WindowsTerminal.exe process
                // and exits — same launcher/real-process name mismatch as the class comment above.
                if (string.Equals(processName, "wt", StringComparison.OrdinalIgnoreCase) &&
                    string.Equals(proc.ProcessName, "WindowsTerminal", StringComparison.OrdinalIgnoreCase))
                {
                    result.Add(proc);
                    continue;
                }

                // 3. Executable path match — MainModule.FileName threw for elevated processes and
                // cost 1.5-4.8s/press; QueryFullProcessImageName doesn't throw and costs ~10ms.
                if (!string.IsNullOrEmpty(fullTarget))
                {
                    var procPath = RunningApps.GetProcessImagePath((uint)proc.Id);
                    if (procPath != null && string.Equals(Path.GetFullPath(procPath), fullTarget, StringComparison.OrdinalIgnoreCase))
                    {
                        result.Add(proc);
                        continue;
                    }
                }
            }
            catch
            {
                // Ignore other exceptions for this process
            }
        }
        return result;
    }

    private static IntPtr FindWindowForProcess(Process proc)
    {
        if (proc.MainWindowHandle != IntPtr.Zero)
            return proc.MainWindowHandle;

        IntPtr foundWindow = IntPtr.Zero;
        EnumWindows((hWnd, lParam) =>
        {
            GetWindowThreadProcessId(hWnd, out uint processId);
            if (processId == proc.Id && IsWindowVisible(hWnd))
            {
                var sb = new System.Text.StringBuilder(256);
                GetWindowText(hWnd, sb, 256);
                if (sb.Length > 0)
                {
                    foundWindow = hWnd;
                    return false; // Stop enumeration
                }
            }

            // UWP ApplicationFrameHost Fallback:
            // If the process we are looking for is Calculator, and we see a visible window owned by 
            // ApplicationFrameHost whose title is "Calculator", focus that window handle.
            if (IsWindowVisible(hWnd) && (string.Equals(proc.ProcessName, "CalculatorApp", StringComparison.OrdinalIgnoreCase) || 
                                          string.Equals(proc.ProcessName, "Calculator", StringComparison.OrdinalIgnoreCase)))
            {
                var sb = new System.Text.StringBuilder(256);
                GetWindowText(hWnd, sb, 256);
                if (string.Equals(sb.ToString(), "Calculator", StringComparison.OrdinalIgnoreCase))
                {
                    try
                    {
                        var winProc = Process.GetProcessById((int)processId);
                        if (string.Equals(winProc.ProcessName, "ApplicationFrameHost", StringComparison.OrdinalIgnoreCase))
                        {
                            foundWindow = hWnd;
                            return false; // Stop enumeration
                        }
                    }
                    catch { }
                }
            }

            // Console-host fallback: powershell.exe/cmd.exe/pwsh.exe don't own their visible
            // window. On older Windows a per-instance conhost.exe does (ConsoleWindowClass check
            // below). On Windows 11 with the default "Windows Terminal" setting, the OS silently
            // hosts it inside WindowsTerminal.exe instead — a completely different process from
            // the one that was actually launched. Match either.
            if (IsWindowVisible(hWnd) && foundWindow == IntPtr.Zero &&
                (string.Equals(proc.ProcessName, "powershell", StringComparison.OrdinalIgnoreCase) ||
                 string.Equals(proc.ProcessName, "pwsh", StringComparison.OrdinalIgnoreCase) ||
                 string.Equals(proc.ProcessName, "cmd", StringComparison.OrdinalIgnoreCase)))
            {
                try
                {
                    var winProc = Process.GetProcessById((int)processId);
                    if (string.Equals(winProc.ProcessName, "WindowsTerminal", StringComparison.OrdinalIgnoreCase))
                    {
                        foundWindow = hWnd;
                        return false; // Stop enumeration
                    }
                }
                catch { }

                var cls = new System.Text.StringBuilder(256);
                GetClassName(hWnd, cls, 256);
                if (string.Equals(cls.ToString(), "ConsoleWindowClass", StringComparison.OrdinalIgnoreCase))
                {
                    foundWindow = hWnd;
                    return false; // Stop enumeration
                }
            }

            return true; // Continue
        }, IntPtr.Zero);

        return foundWindow;
    }

    private static string? ResolveShortcutTarget(string lnkPath)
    {
        try
        {
            var shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType == null) return null;
            dynamic shell = Activator.CreateInstance(shellType)!;
            dynamic shortcut = shell.CreateShortcut(lnkPath);
            string? target = shortcut.TargetPath as string;
            return string.IsNullOrWhiteSpace(target) ? null : target;
        }
        catch
        {
            return null;
        }
    }

    // AttachThreadInput alone doesn't always beat Windows' "recent real input" gate on
    // SetForegroundWindow (taskbar icon just blinks) — combine AllowSetForegroundWindow,
    // a synthetic Alt tap, BringWindowToTop, SetForegroundWindow, and SwitchToThisWindow fallback.
    private static void ForceForegroundWindow(IntPtr hWnd)
    {
        if (hWnd == IntPtr.Zero) return;
        if (IsIconic(hWnd))
            ShowWindow(hWnd, SW_RESTORE);

        if (GetForegroundWindow() == hWnd)
            return;

        uint currentThreadId = GetCurrentThreadId();
        IntPtr foregroundWindow = GetForegroundWindow();
        uint foregroundThreadId = GetWindowThreadProcessId(foregroundWindow, out _);

        bool attached = false;
        try
        {
            AllowSetForegroundWindow(-1);
            if (foregroundThreadId != 0 && foregroundThreadId != currentThreadId)
            {
                attached = AttachThreadInput(currentThreadId, foregroundThreadId, true);
            }

            if (VirtualKey.TryGetCode("Alt", out var altVk))
            {
                var altTap = new[] { KeyInput(altVk, keyUp: false), KeyInput(altVk, keyUp: true) };
                SendInput((uint)altTap.Length, altTap, Marshal.SizeOf(typeof(INPUT)));
            }

            BringWindowToTop(hWnd);
            SetForegroundWindow(hWnd);
            if (GetForegroundWindow() != hWnd)
            {
                SwitchToThisWindow(hWnd, true);
            }
        }
        finally
        {
            if (attached)
            {
                AttachThreadInput(currentThreadId, foregroundThreadId, false);
            }
        }
    }

    private async Task<(bool, string?)> ExecuteMediaControlAsync(string? command)
    {
        if (string.IsNullOrWhiteSpace(command))
            return (false, "media_control action has no command");

        // Volume/mute are OS-level (master volume, no app involved) — the legacy hardware key
        // already lands reliably, no session to target.
        if (command is "VolumeUp" or "VolumeDown" or "VolumeMute")
            return ExecuteHotkey(new List<string> { command });

        // Play/Pause/Next/Prev route through whichever app currently owns the media session —
        // same as a physical keyboard's media keys. SendInput reports "sent" even when Windows
        // silently drops the key because the wrong (or no) app is targeted, so there's no way to
        // tell it failed. The Media Control API talks to a specific session directly and returns
        // a real success/failure result instead of a guess.
        try
        {
            var sessionManager = await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
            var allSessions = sessionManager.GetSessions();

            // GetCurrentSession() can point at a stale session — e.g. a browser tab that just
            // entered Picture-in-Picture stops being "current" from Windows' point of view even
            // though it's still playing. Previously this picked exactly one "most likely"
            // session and gave up on it alone — if THAT session's Try*Async rejected the command
            // (e.g. a session mid-transition that doesn't support Next/Prev at that instant), the
            // whole thing fell through to the flaky hardware-key fallback even though a second,
            // perfectly valid session existed. Now every plausible candidate is tried, in order of
            // likelihood, before giving up — Playing sessions first, then Paused, then whatever
            // Windows currently calls "current", then every other session (Stopped/Changing/etc.)
            // as a last resort — a session in an odd transient state can still legitimately
            // accept a command right now even though its last-known status wasn't Playing/Paused.
            var candidates = allSessions
                .Where(s => s.GetPlaybackInfo()?.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing)
                .Concat(allSessions.Where(s => s.GetPlaybackInfo()?.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Paused))
                .ToList();

            var current = sessionManager.GetCurrentSession();
            if (current is not null && !candidates.Contains(current))
                candidates.Add(current);

            foreach (var s in allSessions)
                if (!candidates.Contains(s))
                    candidates.Add(s);

            foreach (var session in candidates)
            {
                // A bad session throwing shouldn't sink the rest of the candidates.
                try
                {
                    // Skip a candidate that doesn't even declare support for this control —
                    // most common with browser tabs whose page never wired up a next/previous
                    // handler; trying it anyway just wastes the attempt.
                    var controls = session.GetPlaybackInfo()?.Controls;
                    bool supported = command switch
                    {
                        "PlayPause" => controls?.IsPlayEnabled == true || controls?.IsPauseEnabled == true,
                        "NextTrack" => controls?.IsNextEnabled == true,
                        "PrevTrack" => controls?.IsPreviousEnabled == true,
                        _ => false
                    };
                    if (!supported) continue;

                    // TryTogglePlayPauseAsync returning true only means Windows delivered the
                    // command to the session — NOT that the app acted on it. Browser media
                    // sessions (Chrome/Edge/YouTube etc.) are the most common offender: they
                    // report delivery success and then silently do nothing. For PlayPause this is
                    // cheaply verifiable (Playing/Paused is directly observable), so re-check the
                    // actual state instead of trusting the delivery result, and keep trying other
                    // candidates if nothing changed. Next/Prev don't get the same treatment — the
                    // only observable signal (track metadata) can lag a real skip by more than our
                    // wait, and retrying on a false negative there risks a second, redundant skip.
                    if (command == "PlayPause")
                    {
                        bool playingBefore = session.GetPlaybackInfo()?.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
                        bool sent = await session.TryTogglePlayPauseAsync();
                        if (!sent) continue;

                        await Task.Delay(250);
                        bool playingAfter = session.GetPlaybackInfo()?.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
                        if (playingAfter != playingBefore)
                            return (true, null);
                        // Delivered but nothing observably changed — try the next candidate.
                    }
                    else
                    {
                        bool ok = command switch
                        {
                            "NextTrack" => await session.TrySkipNextAsync(),
                            "PrevTrack" => await session.TrySkipPreviousAsync(),
                            _ => false
                        };
                        if (ok)
                            return (true, null);
                    }
                }
                catch
                {
                    // Try the next candidate.
                }
            }
        }
        catch
        {
            // No active session / API unsupported on this Windows build — fall through to the
            // legacy hardware key below rather than failing outright.
        }

        // Chromium (Chrome/Edge/Brave/...) has a known bug: putting a tab's video into
        // Picture-in-Picture can permanently drop that tab's OS media-session registration —
        // GetSessions() above returns nothing, and even the legacy hardware key below reaches
        // nobody, since Windows has no session left to route it to. This is unrecoverable until
        // the page loads new media (confirmed live: exiting PiP alone does NOT restore it). The
        // floating PiP window itself is still real and focusable though, and Space toggles an
        // HTML5 <video>'s play/pause natively in every Chromium browser — independent of the
        // broken session — so try that before giving up. No such recovery exists for
        // next/previous track: those are purely JS handlers wired through the same dead session.
        if (command == "PlayPause" && TryTogglePictureInPictureVideo())
            return (true, null);

        string keyName = command switch
        {
            "PlayPause" => "MediaPlayPause",
            "NextTrack" => "MediaNextTrack",
            "PrevTrack" => "MediaPrevTrack",
            _ => command
        };
        return ExecuteHotkey(new List<string> { keyName });
    }

    /// <summary>Finds a Chromium Picture-in-Picture window ("Picture in picture" title, used by
    /// Chrome/Edge/Brave/Opera/Vivaldi alike) and sends it Space, which toggles HTML5 video
    /// play/pause directly — bypassing the OS media-session pipeline entirely.</summary>
    private static bool TryTogglePictureInPictureVideo()
    {
        IntPtr pipWindow = IntPtr.Zero;
        EnumWindows((hWnd, _) =>
        {
            if (!IsWindowVisible(hWnd)) return true;
            var sb = new System.Text.StringBuilder(256);
            GetWindowText(hWnd, sb, 256);
            if (string.Equals(sb.ToString(), "Picture in picture", StringComparison.OrdinalIgnoreCase))
            {
                pipWindow = hWnd;
                return false; // Stop enumeration
            }
            return true;
        }, IntPtr.Zero);

        if (pipWindow == IntPtr.Zero || !VirtualKey.TryGetCode("Space", out var spaceVk))
            return false;

        ForceForegroundWindow(pipWindow);
        Thread.Sleep(60); // let the focus change land before the key does

        SendInput(1, new[] { KeyInput(spaceVk, keyUp: false) }, Marshal.SizeOf(typeof(INPUT)));
        Thread.Sleep(40);
        SendInput(1, new[] { KeyInput(spaceVk, keyUp: true) }, Marshal.SizeOf(typeof(INPUT)));
        return true;
    }

    private (bool, string?) ExecuteOpenUrl(string? url)
    {
        if (string.IsNullOrWhiteSpace(url))
            return (false, "open_url action has no URL");

        // Sanitize protocol
        if (!url.StartsWith("http://") && !url.StartsWith("https://"))
            url = "https://" + url;

        Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
        return (true, null);
    }

    private (bool, string?) ExecuteRunCommand(string? command)
    {
        if (string.IsNullOrWhiteSpace(command))
            return (false, "run_command action has no command");

        Process.Start(new ProcessStartInfo("cmd.exe", $"/c {command}")
        {
            CreateNoWindow = true,
            UseShellExecute = false
        });
        return (true, null);
    }

    private (bool, string?) ExecuteTextSnippet(string? text)
    {
        if (text is null)
            return (false, "text_snippet has no text");

        System.Windows.Application.Current.Dispatcher.Invoke(() =>
        {
            string? oldText = System.Windows.Clipboard.ContainsText() ? System.Windows.Clipboard.GetText() : null;
            System.Windows.Clipboard.SetText(text);

            // Control (0x11) + V (0x56)
            var inputs = new INPUT[]
            {
                KeyInput(0x11, keyUp: false),
                KeyInput(0x56, keyUp: false),
                KeyInput(0x56, keyUp: true),
                KeyInput(0x11, keyUp: true)
            };
            SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(INPUT)));

            Task.Delay(100).ContinueWith(_ =>
            {
                System.Windows.Application.Current.Dispatcher.Invoke(() =>
                {
                    if (oldText != null)
                        System.Windows.Clipboard.SetText(oldText);
                    else
                        System.Windows.Clipboard.Clear();
                });
            });
        });

        return (true, null);
    }

    private static INPUT KeyInput(ushort vk, bool keyUp)
    {
        uint flags = keyUp ? KEYEVENTF_KEYUP : 0;
        if (VirtualKey.IsExtended(vk))
            flags |= KEYEVENTF_EXTENDEDKEY;

        return new INPUT
        {
            type = INPUT_KEYBOARD,
            U = new InputUnion
            {
                ki = new KEYBDINPUT
                {
                    wVk = vk,
                    wScan = 0,
                    dwFlags = flags,
                    time = 0,
                    dwExtraInfo = IntPtr.Zero
                }
            }
        };
    }

    // ---- P/Invoke boilerplate for SendInput ----

    private const int INPUT_KEYBOARD = 1;
    private const int INPUT_MOUSE = 0;
    private const uint KEYEVENTF_EXTENDEDKEY = 0x0001;
    private const uint KEYEVENTF_KEYUP = 0x0002;
    private const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
    private const uint MOUSEEVENTF_LEFTUP = 0x0004;
    private const uint MOUSEEVENTF_RIGHTDOWN = 0x0008;
    private const uint MOUSEEVENTF_RIGHTUP = 0x0010;

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);

    [DllImport("user32.dll")]
    private static extern bool SetCursorPos(int X, int Y);

    // ---- P/Invoke boilerplate for focus-existing-window (TryFocusExistingWindow) ----

    private const int SW_RESTORE = 9;

    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
    private static extern int GetWindowText(IntPtr hWnd, System.Text.StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
    private static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder lpClassName, int nMaxCount);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool BringWindowToTop(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern void SwitchToThisWindow(IntPtr hWnd, bool fAltTab);

    [DllImport("user32.dll")]
    private static extern bool AllowSetForegroundWindow(int dwProcessId);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    private static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    [StructLayout(LayoutKind.Sequential)]
    private struct INPUT
    {
        public uint type;
        public InputUnion U;
    }

    [StructLayout(LayoutKind.Explicit)]
    private struct InputUnion
    {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
        [FieldOffset(0)] public HARDWAREINPUT hi;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct KEYBDINPUT
    {
        public ushort wVk;
        public ushort wScan;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MOUSEINPUT
    {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct HARDWAREINPUT
    {
        public uint uMsg;
        public ushort wParamL;
        public ushort wParamH;
    }
}
