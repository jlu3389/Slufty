param(
    [string]$ExePath = "",
    [string]$WorkDir = "",
    [string]$OutDir = "",
    [string]$Filter = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $WorkDir) { $WorkDir = $RepoRoot }
if (-not $ExePath) { $ExePath = Join-Path $RepoRoot "target\debug\slufy.exe" }
if (-not $OutDir)  { $OutDir  = Join-Path $RepoRoot "target\screenshots" }

if (-not $SkipBuild) {
    Push-Location $RepoRoot
    try { cargo build --bin slufy } finally { Pop-Location }
}

Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Runtime.InteropServices;

public class SlufyWinCapture {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT {
        public int X;
        public int Y;
    }

    public const uint WM_NCHITTEST   = 0x0084;
    public const uint WM_KEYDOWN     = 0x0100;
    public const uint WM_KEYUP       = 0x0101;
    public const uint WM_CHAR        = 0x0102;
    public const uint WM_MOUSEMOVE   = 0x0200;
    public const uint WM_LBUTTONDOWN = 0x0201;
    public const uint WM_LBUTTONUP   = 0x0202;
    public const uint WM_RBUTTONDOWN = 0x0204;
    public const uint WM_RBUTTONUP   = 0x0205;
    public const int  MK_LBUTTON     = 0x0001;
    public const int  MK_RBUTTON     = 0x0002;
    public const int  HTCLIENT       = 1;
    public const int  HTCAPTION      = 2;

    [DllImport("user32.dll")]
    public static extern bool ClientToScreen(IntPtr hWnd, ref POINT lpPoint);

    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();

    [DllImport("user32.dll")]
    public static extern uint GetDpiForWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool InvalidateRect(IntPtr hWnd, IntPtr lpRect, bool bErase);

    [DllImport("user32.dll")]
    public static extern bool UpdateWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

    [DllImport("user32.dll")]
    public static extern bool PostMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern IntPtr SendMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    public static bool HasNonBlackInterior(System.Drawing.Bitmap bmp) {
        int w = bmp.Width;
        int h = bmp.Height;
        if (w < 100 || h < 100) return false;
        int lit = 0;
        int stepX = Math.Max(1, w / 24);
        int stepY = Math.Max(1, (h - 80) / 18);
        for (int y = 40; y < h - 40; y += stepY) {
            for (int x = 20; x < w - 20; x += stepX) {
                var c = bmp.GetPixel(x, y);
                if (c.R + c.G + c.B > 18) {
                    lit++;
                    if (lit >= 12) return true;
                }
            }
        }
        return false;
    }

    public static int DiffPixels(System.Drawing.Bitmap a, System.Drawing.Bitmap b) {
        if (a == null || b == null || a.Width != b.Width || a.Height != b.Height) return -1;
        int diff = 0;
        for (int y = 0; y < a.Height; y += 4) {
            for (int x = 0; x < a.Width; x += 4) {
                if (a.GetPixel(x, y).ToArgb() != b.GetPixel(x, y).ToArgb()) {
                    diff++;
                }
            }
        }
        return diff;
    }

    public static System.Drawing.Bitmap CaptureWindowNonBlack(IntPtr hWnd, out int w, out int h) {
        RECT rect;
        GetWindowRect(hWnd, out rect);
        w = rect.Right - rect.Left;
        h = rect.Bottom - rect.Top;
        if (w <= 0 || h <= 0) {
            throw new Exception("Invalid window bounds " + w + "x" + h);
        }

        const uint WM_SHOWWINDOW = 0x0018;

        for (int attempt = 0; attempt < 4; attempt++) {
            if (attempt == 1) {
                System.Threading.Thread.Sleep(180);
            } else if (attempt >= 2) {
                PostMessageW(hWnd, WM_SHOWWINDOW, new IntPtr(1), IntPtr.Zero);
                System.Threading.Thread.Sleep(220);
            }

            var bmp = new System.Drawing.Bitmap(w, h);
            using (var gfx = System.Drawing.Graphics.FromImage(bmp)) {
                IntPtr hdc = gfx.GetHdc();
                bool ok = PrintWindow(hWnd, hdc, 2); // PW_RENDERFULLCONTENT
                gfx.ReleaseHdc(hdc);

                if (ok && HasNonBlackInterior(bmp)) {
                    return bmp;
                }
            }
            bmp.Dispose();
        }
        return null;
    }

    public static IntPtr MakeLParam(int lo, int hi) {
        int packed = ((hi & 0xFFFF) << 16) | (lo & 0xFFFF);
        return new IntPtr(packed);
    }

    public static void SendChar(IntPtr hWnd, char ch, int afterMs = 95) {
        PostMessageW(hWnd, WM_CHAR, new IntPtr((int)ch), new IntPtr(1));
        System.Threading.Thread.Sleep(afterMs);
    }

    public static void SendKeyTap(IntPtr hWnd, int vk, int afterMs = 115) {
        PostMessageW(hWnd, WM_KEYDOWN, new IntPtr(vk), new IntPtr(1));
        System.Threading.Thread.Sleep(35);
        PostMessageW(hWnd, WM_KEYUP, new IntPtr(vk), unchecked((IntPtr)(int)0xC0000001));
        System.Threading.Thread.Sleep(afterMs);
    }

    public static int HitTestClientPoint(IntPtr hWnd, int clientX, int clientY) {
        IntPtr clientPos = MakeLParam(clientX, clientY);
        SendMessageW(hWnd, WM_MOUSEMOVE, IntPtr.Zero, clientPos);
        System.Threading.Thread.Sleep(70);
        POINT pt = new POINT { X = clientX, Y = clientY };
        ClientToScreen(hWnd, ref pt);
        IntPtr screenPos = MakeLParam(pt.X, pt.Y);
        return (int)SendMessageW(hWnd, WM_NCHITTEST, IntPtr.Zero, screenPos);
    }

    public static int SendRealLeftClick(IntPtr hWnd, int clientX, int clientY) {
        int hit = HitTestClientPoint(hWnd, clientX, clientY);
        if (hit != HTCLIENT) {
            return hit;
        }
        IntPtr pos = MakeLParam(clientX, clientY);
        SendMessageW(hWnd, WM_MOUSEMOVE, IntPtr.Zero, pos);
        System.Threading.Thread.Sleep(50);
        SendMessageW(hWnd, WM_LBUTTONDOWN, new IntPtr(MK_LBUTTON), pos);
        System.Threading.Thread.Sleep(60);
        SendMessageW(hWnd, WM_LBUTTONUP, IntPtr.Zero, pos);
        System.Threading.Thread.Sleep(260);
        // Gentle mouse jitter to flush flip-sequential swapchain ring cleanly.
        SendMessageW(hWnd, WM_MOUSEMOVE, IntPtr.Zero, MakeLParam(clientX + 2, clientY));
        System.Threading.Thread.Sleep(90);
        SendMessageW(hWnd, WM_MOUSEMOVE, IntPtr.Zero, pos);
        System.Threading.Thread.Sleep(180);
        return hit;
    }

    public static double MeanBrightness(System.Drawing.Bitmap bmp) {
        long sum = 0;
        long count = 0;
        for (int y = 90; y < bmp.Height - 60; y += 8) {
            for (int x = 40; x < bmp.Width - 40; x += 8) {
                var c = bmp.GetPixel(x, y);
                sum += (c.R + c.G + c.B) / 3;
                count++;
            }
        }
        return count > 0 ? (double)sum / count : 0.0;
    }

    public static void SendRightClick(IntPtr hWnd, int clientX, int clientY) {
        IntPtr pos = MakeLParam(clientX, clientY);
        SendMessageW(hWnd, WM_MOUSEMOVE, IntPtr.Zero, pos);
        SendMessageW(hWnd, WM_RBUTTONDOWN, new IntPtr(MK_RBUTTON), pos);
        SendMessageW(hWnd, WM_RBUTTONUP, IntPtr.Zero, pos);
        System.Threading.Thread.Sleep(250);
        // Navigate inside the open PopupMenu (Down x3, Up x2 -> lands on item #1)
        // so DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL flushes the rendered popup buffer even on locked desktops.
        SendKeyTap(hWnd, 0x28);
        SendKeyTap(hWnd, 0x28);
        SendKeyTap(hWnd, 0x28);
        SendKeyTap(hWnd, 0x26);
        SendKeyTap(hWnd, 0x26);
        System.Threading.Thread.Sleep(250);
    }
}
"@

[SlufyWinCapture]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$modes = @(
    @{ Name = "01_default_dark";       Args = @();                            Action = "none" },
    @{ Name = "02_quick_view";         Args = @("--demo", "quick-view");      Action = "none" },
    @{ Name = "03_palette";            Args = @("--demo", "palette");         Action = "none" },
    @{ Name = "04_bench_100k";         Args = @("--demo", "bench-100k");      Action = "none" },
    @{ Name = "05_light_theme";        Args = @("--demo", "light");           Action = "none" },
    @{ Name = "06_live_keyboard_nav";  Args = @();                            Action = "keyboard-nav" },
    @{ Name = "07_context_menu_file";  Args = @();                            Action = "right-click-file" },
    @{ Name = "08_context_menu_blank"; Args = @();                            Action = "right-click-blank" },
    @{ Name = "09_live_f3_lister";     Args = @();                            Action = "live-f3-lister" },
    @{ Name = "10_confirm_copy";       Args = @("--demo", "confirm-copy");    Action = "none" },
    @{ Name = "11_conflict_dialog";    Args = @("--demo", "conflict");        Action = "none" },
    @{ Name = "12_progress_card";      Args = @("--demo", "progress");        Action = "none" },
    @{ Name = "13_confirm_delete";     Args = @("--demo", "confirm-delete");  Action = "none" },
    @{ Name = "15_hotlist";            Args = @("--demo", "hotlist");         Action = "none" },
    @{ Name = "16_history";            Args = @("--demo", "history");         Action = "none" },
    @{ Name = "17_vertical_cmdline";   Args = @("--demo", "vertical");        Action = "none" },
    @{ Name = "18_archive_browse";     Args = @("--demo", "archive-browse");  Action = "none" },
    @{ Name = "19_pack_dialog";        Args = @("--demo", "pack-dialog");     Action = "none" },
    @{ Name = "20_archive_test";       Args = @("--demo", "archive-test");    Action = "none" },
    @{ Name = "21_image_viewer";       Args = @("--demo", "image-viewer");    Action = "none" },
    @{ Name = "22_search_modal";       Args = @("--demo", "search");          Action = "none" },
    @{ Name = "23_mrt_modal";          Args = @("--demo", "mrt");             Action = "none" },
    @{ Name = "24_diff_modal";         Args = @("--demo", "diff");            Action = "none" },
    @{ Name = "25_sync_modal";         Args = @("--demo", "sync");            Action = "none" },
    @{ Name = "26_checksum_dups";      Args = @("--demo", "checksum");        Action = "none" },
    @{ Name = "27_dir_tree";           Args = @("--demo", "tree");            Action = "none" },
    @{ Name = "28_thumbnails";         Args = @("--demo", "thumbs");          Action = "none" },
    @{ Name = "29_settings";           Args = @("--demo", "settings");        Action = "none" },
    @{ Name = "30_ftp_manager";        Args = @("--demo", "ftp");             Action = "none" },
    @{ Name = "31_transfer_queue";     Args = @("--demo", "queue");           Action = "none" },
    @{ Name = "32_plugin_manager";     Args = @("--demo", "plugins");         Action = "none" },
    @{ Name = "33_help_sysinfo";       Args = @("--demo", "help");            Action = "none" },
    @{ Name = "34_utilities";          Args = @("--demo", "utilities");       Action = "none" },
    @{ Name = "35_english_i18n";       Args = @("--demo", "english");         Action = "none" },
    @{ Name = "36_live_click_theme_light";Args = @($WorkDir, (Join-Path $WorkDir "crates\slufy-core\src")); Action = "live-click-theme" },
    @{ Name = "37_live_click_lang_en";    Args = @($WorkDir, (Join-Path $WorkDir "crates\slufy-core\src")); Action = "live-click-lang" },
    @{ Name = "38_live_click_settings";   Args = @($WorkDir, (Join-Path $WorkDir "crates\slufy-core\src")); Action = "live-click-settings" },
    @{ Name = "39_live_click_menu_tools"; Args = @($WorkDir, (Join-Path $WorkDir "crates\slufy-core\src")); Action = "live-click-menu-tools" },
    @{ Name = "40_live_click_quick_view"; Args = @($WorkDir, (Join-Path $WorkDir "crates\slufy-core\src")); Action = "live-click-quick-view" }
)

foreach ($m in $modes) {
    if ($Filter -and ($m.Name -notmatch $Filter)) {
        continue
    }
    $outPath = Join-Path $OutDir ($m.Name + ".png")
    $captured = $false

    for ($launchTry = 1; $launchTry -le 6 -and -not $captured; $launchTry++) {
        if ($m.Args.Count -gt 0) {
            $proc = Start-Process -FilePath $ExePath -WorkingDirectory $WorkDir -ArgumentList $m.Args -PassThru
        } else {
            $proc = Start-Process -FilePath $ExePath -WorkingDirectory $WorkDir -PassThru
        }

        try {
            $hwnd = [IntPtr]::Zero
            for ($i = 0; $i -lt 50; $i++) {
                Start-Sleep -Milliseconds 100
                $proc.Refresh()
                if ($proc.MainWindowHandle -ne [IntPtr]::Zero -and [SlufyWinCapture]::IsWindowVisible($proc.MainWindowHandle)) {
                    $hwnd = $proc.MainWindowHandle
                    break
                }
            }
            if ($hwnd -eq [IntPtr]::Zero) {
                continue
            }

            Start-Sleep -Milliseconds 900

            $isInteractive = ($m.Action -ne "none")
            $baseBmp = $null
            if ($isInteractive) {
                $bw = 0; $bh = 0
                $baseBmp = [SlufyWinCapture]::CaptureWindowNonBlack($hwnd, [ref]$bw, [ref]$bh)
                if ($null -eq $baseBmp) {
                    continue
                }
            }

            try {
                $clientRect = New-Object SlufyWinCapture+RECT
                [SlufyWinCapture]::GetClientRect($hwnd, [ref]$clientRect) | Out-Null
                $cw = $clientRect.Right - $clientRect.Left
                $ch = $clientRect.Bottom - $clientRect.Top
                $dpi = [SlufyWinCapture]::GetDpiForWindow($hwnd)
                if ($dpi -lt 96) { $dpi = 96 }
                $dpiScale = $dpi / 96.0

                switch ($m.Action) {
                    "keyboard-nav" {
                        # VK_DOWN=0x28, VK_SPACE=0x20, VK_TAB=0x09, VK_F7=0x76
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 120)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x20, 140)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x20, 140)
                        Start-Sleep -Milliseconds 250
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x09, 150)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 140)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x76, 200)
                        # Type into the opened inline `新建目录` input bar, then move caret Left/Right twice
                        # so the full `"new_dir"` string flushes through the flip-sequential swapchain ring.
                        foreach ($ch in "new_dir".ToCharArray()) {
                            [SlufyWinCapture]::SendChar($hwnd, $ch, 90)
                        }
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x25, 100) # Left
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x27, 100) # Right
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x25, 100) # Left
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x27, 100) # Right
                        Start-Sleep -Milliseconds 300
                    }
                    "right-click-file" {
                        # Right-click on row 1 (`commands.rs`) inside the right pane (`crates/slufy-core/src`).
                        # With TitleBar(34) + MenuToolbar(34) + VolumeBar(32) + Tabs(32) + Nav(36) + Header(28) = 196,
                        # row 0 (`..`) is 196..224 and row 1 center = ~238 logical px.
                        $rx = [int]($cw * 0.72)
                        $ry = [int](238 * $dpiScale)
                        [SlufyWinCapture]::SendRightClick($hwnd, $rx, $ry)
                    }
                    "right-click-blank" {
                        # Right-click on empty panel space below file rows in the left pane.
                        $bx = [int]($cw * 0.22)
                        $by = [int]($ch * 0.78)
                        [SlufyWinCapture]::SendRightClick($hwnd, $bx, $by)
                    }
                    "live-f3-lister" {
                        # Verify F3 works directly without opening Quick View first:
                        # Tab -> Right pane (`crates/slufy-core/src`), Down -> first .rs file, F3 -> fullscreen Lister!
                        # VK_TAB=0x09, VK_DOWN=0x28, VK_F3=0x72, VK_UP=0x26
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x09, 150)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 150)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x72, 250)
                        # Scroll 1 line down and back to line 1 twice to flush flip-sequential swapchain ring.
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 110)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 110)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 110)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 110)
                        Start-Sleep -Milliseconds 250
                    }
                    "live-click-theme" {
                        # First assert TitleBar midpoint IS draggable HTCAPTION(2), while toolbar buttons ARE HTCLIENT(1).
                        $titleHit = [SlufyWinCapture]::HitTestClientPoint($hwnd, [int]($cw * 0.5), [int](16 * $dpiScale))
                        if ($titleHit -ne [SlufyWinCapture]::HTCAPTION) {
                            throw "TitleBar drag hit-test expected HTCAPTION(2), got $titleHit"
                        }
                        # Far-right toolbar Theme button (`☀`), center ~19 logical px from right edge, y=51 logical px.
                        $bx = $cw - [int](19 * $dpiScale)
                        $by = [int](51 * $dpiScale)
                        $hit = [SlufyWinCapture]::SendRealLeftClick($hwnd, $bx, $by)
                        if ($hit -ne [SlufyWinCapture]::HTCLIENT) {
                            throw "Theme button hit-test FAILED: expected HTCLIENT(1), got $hit"
                        }
                        # Flush flip-sequential swapchain ring.
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 90)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 90)
                    }
                    "live-click-lang" {
                        # Language button (`🌐 中文`), immediately left of Theme button (~58 logical px from right edge).
                        $bx = $cw - [int](58 * $dpiScale)
                        $by = [int](50 * $dpiScale)
                        $hit = [SlufyWinCapture]::SendRealLeftClick($hwnd, $bx, $by)
                        if ($hit -ne [SlufyWinCapture]::HTCLIENT) {
                            throw "Language button hit-test FAILED: expected HTCLIENT(1), got $hit"
                        }
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 90)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 90)
                    }
                    "live-click-settings" {
                        # Settings button (`⚙ 设置`), immediately left of Language button (~114 logical px from right edge).
                        $bx = $cw - [int](114 * $dpiScale)
                        $by = [int](50 * $dpiScale)
                        $hit = [SlufyWinCapture]::SendRealLeftClick($hwnd, $bx, $by)
                        if ($hit -ne [SlufyWinCapture]::HTCLIENT) {
                            throw "Settings button hit-test FAILED: expected HTCLIENT(1), got $hit"
                        }
                        Start-Sleep -Milliseconds 180
                        [SlufyWinCapture]::SendMessageW($hwnd, [SlufyWinCapture]::WM_MOUSEMOVE, [IntPtr]::Zero, [SlufyWinCapture]::MakeLParam([int]($cw * 0.5), [int]($ch * 0.5))) | Out-Null
                        Start-Sleep -Milliseconds 150
                    }
                    "live-click-menu-tools" {
                        # Left Menu Bar: 文件(26) 选择(64) 视图(102) 工具(140)
                        $bx = [int](140 * $dpiScale)
                        $by = [int](50 * $dpiScale)
                        $hit = [SlufyWinCapture]::SendRealLeftClick($hwnd, $bx, $by)
                        if ($hit -ne [SlufyWinCapture]::HTCLIENT) {
                            throw "Tools menu button hit-test FAILED: expected HTCLIENT(1), got $hit"
                        }
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 100)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 100)
                        Start-Sleep -Milliseconds 200
                    }
                    "live-click-quick-view" {
                        # Preview button (`预览`), left of Command Palette (~228 logical px from right edge).
                        $bx = $cw - [int](228 * $dpiScale)
                        $by = [int](50 * $dpiScale)
                        $hit = [SlufyWinCapture]::SendRealLeftClick($hwnd, $bx, $by)
                        if ($hit -ne [SlufyWinCapture]::HTCLIENT) {
                            throw "Quick View button hit-test FAILED: expected HTCLIENT(1), got $hit"
                        }
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 110)
                        [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 110)
                    }
                }

                $w = 0
                $h = 0
                $bmp = [SlufyWinCapture]::CaptureWindowNonBlack($hwnd, [ref]$w, [ref]$h)
                if ($null -ne $bmp) {
                    $diffPx = -1
                    if ($isInteractive) {
                        $diffPx = [SlufyWinCapture]::DiffPixels($baseBmp, $bmp)
                        if ($diffPx -lt 400) {
                            $bmp.Dispose()
                            continue
                        }
                        if ($m.Action -eq "live-click-theme") {
                            $bBefore = [SlufyWinCapture]::MeanBrightness($baseBmp)
                            $bAfter = [SlufyWinCapture]::MeanBrightness($bmp)
                            if ($bAfter -lt ($bBefore + 80.0)) {
                                $bmp.Dispose()
                                continue
                            }
                        }
                    }
                    $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
                    $bmp.Dispose()
                    $sizeBytes = (Get-Item $outPath).Length
                    if ($isInteractive) {
                        Write-Output "Captured $outPath (${w}x${h}, ${sizeBytes} B, diff=${diffPx}, try=$launchTry)"
                    } else {
                        Write-Output "Captured $outPath (${w}x${h}, ${sizeBytes} B, try=$launchTry)"
                    }
                    $captured = $true
                }
            } finally {
                if ($null -ne $baseBmp) { $baseBmp.Dispose() }
            }
        } finally {
            if (-not $proc.HasExited) {
                $null = $proc.CloseMainWindow()
                $null = $proc.WaitForExit(400)
                if (-not $proc.HasExited) {
                    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                }
                Start-Sleep -Milliseconds 200
            }
        }
    }

    if (-not $captured) {
        throw "Failed to capture non-black frame for $($m.Name) after 6 launches"
    }
}

# End-to-end live Win32 keyboard test for F5 real disk Copy on an isolated temp sandbox:
if ($Filter -and ("14_live_f5_copy_done" -notmatch $Filter)) {
    exit 0
}
$e2eCaptured = $false
for ($e2eTry = 1; $e2eTry -le 6 -and -not $e2eCaptured; $e2eTry++) {
    $sandboxRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("slufy_e2e_" + [System.Guid]::NewGuid().ToString("N"))
    $sandboxSrc = Join-Path $sandboxRoot "src"
    $sandboxDst = Join-Path $sandboxRoot "dst"
    New-Item -ItemType Directory -Force -Path $sandboxSrc, $sandboxDst | Out-Null
    $sampleFile = Join-Path $sandboxSrc "hello_slufy.txt"
    Set-Content -Path $sampleFile -Value "Slufy live F5 async copy verification" -Encoding UTF8

    $e2eProc = Start-Process -FilePath $ExePath -WorkingDirectory $WorkDir -ArgumentList @($sandboxSrc, $sandboxDst) -PassThru
    try {
        $hwnd = [IntPtr]::Zero
        for ($i = 0; $i -lt 50; $i++) {
            Start-Sleep -Milliseconds 100
            $e2eProc.Refresh()
            if ($e2eProc.MainWindowHandle -ne [IntPtr]::Zero -and [SlufyWinCapture]::IsWindowVisible($e2eProc.MainWindowHandle)) {
                $hwnd = $e2eProc.MainWindowHandle
                break
            }
        }
        if ($hwnd -eq [IntPtr]::Zero) { continue }
        Start-Sleep -Milliseconds 900
        $bw = 0; $bh = 0
        $e2eBase = [SlufyWinCapture]::CaptureWindowNonBlack($hwnd, [ref]$bw, [ref]$bh)
        if ($null -eq $e2eBase) { continue }
        try {
            # Down -> select `hello_slufy.txt`, F5 (0x74) -> open Copy confirm modal, Enter (0x0D) -> run async copy!
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 130)
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x74, 250)
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x0D, 200)
            Start-Sleep -Milliseconds 700

            $copiedPath = Join-Path $sandboxDst "hello_slufy.txt"
            if (-not (Test-Path $copiedPath)) {
                throw "Live F5 E2E verification FAILED: expected copied file at $copiedPath"
            }

            # Flush flip-sequential swapchain ring with gentle Up/Down pairs back to `hello_slufy.txt`
            # so the refreshed right pane + completion notice are presented.
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 110)
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 110)
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x26, 110)
            [SlufyWinCapture]::SendKeyTap($hwnd, 0x28, 110)
            Start-Sleep -Milliseconds 250

            $w = 0
            $h = 0
            $bmp = [SlufyWinCapture]::CaptureWindowNonBlack($hwnd, [ref]$w, [ref]$h)
            if ($null -ne $bmp) {
                $diffPx = [SlufyWinCapture]::DiffPixels($e2eBase, $bmp)
                if ($diffPx -lt 120) {
                    $bmp.Dispose()
                    continue
                }
                $e2eOut = Join-Path $OutDir "14_live_f5_copy_done.png"
                $bmp.Save($e2eOut, [System.Drawing.Imaging.ImageFormat]::Png)
                $bmp.Dispose()
                $sizeBytes = (Get-Item $e2eOut).Length
                Write-Output "Captured $e2eOut (${w}x${h}, ${sizeBytes} B, diff=${diffPx}, try=$e2eTry) [VERIFIED DISK COPY: $copiedPath]"
                $e2eCaptured = $true
            }
        } finally {
            $e2eBase.Dispose()
        }
    } finally {
        if (-not $e2eProc.HasExited) {
            $null = $e2eProc.CloseMainWindow()
            $null = $e2eProc.WaitForExit(400)
            if (-not $e2eProc.HasExited) {
                Stop-Process -Id $e2eProc.Id -Force -ErrorAction SilentlyContinue
            }
            Start-Sleep -Milliseconds 200
        }
        Remove-Item -Recurse -Force $sandboxRoot -ErrorAction SilentlyContinue
    }
}
if (-not $e2eCaptured) {
    throw "Failed to capture non-black frame for 14_live_f5_copy_done after 6 launches"
}
