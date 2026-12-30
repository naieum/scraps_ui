# Exercise scrapsUI through Windows UI Automation, scoped to a fresh test process.
param(
    [Parameter(Mandatory=$true)][string]$Gallery,
    [int]$TimeoutSeconds = 45
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$File = (Resolve-Path -LiteralPath $Gallery).Path

# Process.MainWindowHandle omits invisible windows in a non-interactive
# session. In that case inspect only threads in the child we just launched.
if (-not ('ScrapsUiTest.Workbench' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;

namespace ScrapsUiTest {
    public static class Workbench {
        private delegate bool Visit(IntPtr window, IntPtr data);
        [DllImport("user32.dll")]
        private static extern bool EnumThreadWindows(int thread, Visit visit, IntPtr data);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)]
        private static extern int GetClassName(IntPtr window, StringBuilder name, int count);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)]
        private static extern int GetWindowText(IntPtr window, StringBuilder text, int count);
        [DllImport("user32.dll")]
        private static extern int GetWindowThreadProcessId(IntPtr window, out int process);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)]
        private static extern bool PostMessage(IntPtr window, int msg, IntPtr w, IntPtr l);
        public static IntPtr Find(Process process, string title) {
            IntPtr found = IntPtr.Zero;
            foreach (ProcessThread thread in process.Threads) {
                EnumThreadWindows(thread.Id, delegate(IntPtr window, IntPtr data) {
                    int owner;
                    var type = new StringBuilder(128);
                    GetWindowThreadProcessId(window, out owner);
                    GetClassName(window, type, type.Capacity);
                    if (owner != process.Id || type.ToString() != "io.github.naieum.scrapsUI.Gallery")
                        return true;
                    var name = new StringBuilder(256);
                    GetWindowText(window, name, name.Capacity);
                    if (name.ToString() != title) return true;
                    found = window;
                    return false;
                }, IntPtr.Zero);
                if (found != IntPtr.Zero) break;
            }
            return found;
        }
        public static void Close(Process process) {
            IntPtr window = Find(process, "scrapsUI Workbench");
            if (window != IntPtr.Zero) PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero);
        }
    }
}
'@
}

function Wait-ScrapsUiButton([System.Diagnostics.Process]$App, [string]$Label,
                           [string]$Title = 'scrapsUI Workbench') {
    $Watch = [Diagnostics.Stopwatch]::StartNew()
    $ByName = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Label)
    $ByKind = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::Button)
    $Match = [System.Windows.Automation.AndCondition]::new($ByName, $ByKind)
    while ($Watch.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        $App.Refresh()
        if ($App.HasExited) { throw "Gallery exited with code $($App.ExitCode)" }
        $Hwnd = [ScrapsUiTest.Workbench]::Find($App, $Title)
        if ($Hwnd -ne [IntPtr]::Zero) {
            try {
                $Window = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
                if ($Window -and $Window.Current.ProcessId -eq $App.Id) {
                    $Button = $Window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $Match)
                    if ($Button -and $Button.Current.ProcessId -eq $App.Id) { return $Button }
                }
            } catch [System.Windows.Automation.ElementNotAvailableException] {
                # The window may be changing its accessibility tree between frames.
            }
        }
        Start-Sleep -Milliseconds 160
    }
    throw "Timed out waiting for UI Automation button $Label in $Title"
}

$TestApp = Start-Process -PassThru -NoNewWindow -FilePath $File -ArgumentList @(
    '--workbench', '--panel', 'tools', '--size', '1010x870')
try {
    $Switch = Wait-ScrapsUiButton $TestApp 'Light'
    $Pattern = $Switch.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $Pattern.Invoke()
    $null = Wait-ScrapsUiButton $TestApp 'Dark'
    $Detach = Wait-ScrapsUiButton $TestApp 'Detach Records'
    $Detach.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $Dock = Wait-ScrapsUiButton $TestApp 'Dock' 'Records'
    $null = Wait-ScrapsUiButton $TestApp 'Copy' 'Records'
    $Dock.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $null = Wait-ScrapsUiButton $TestApp 'Panels'
    $null = Wait-ScrapsUiButton $TestApp 'Copy'
    Write-Output 'Windows UI Automation switched themes, detached Records and redocked it.'
} finally {
    if (-not $TestApp.HasExited) {
        [ScrapsUiTest.Workbench]::Close($TestApp)
        if (-not $TestApp.WaitForExit(10000)) { $TestApp.Kill(); $TestApp.WaitForExit() }
    }
    $TestApp.Dispose()
}
