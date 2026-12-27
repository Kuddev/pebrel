# PSReadLine would edit an unread VT mouse report as keystrokes. Do not
# inspect command history or flush the console: type-ahead belongs to the user.
function global:Remove-PebrelPendingMouseReports {
    try {
        if ([Console]::IsInputRedirected -or -not [Console]::KeyAvailable) { return }
        if (-not ('Pebrel.ConsoleMouseReturn' -as [type])) {
            # No compiler on the normal (empty queue) path. Respect hosts that
            # disallow Add-Type; a missing capability must not block the prompt.
            if ($ExecutionContext.SessionState.LanguageMode -ne 'FullLanguage') { return }
            Microsoft.PowerShell.Utility\Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace Pebrel {
    public static class ConsoleMouseReturn {
        [StructLayout(LayoutKind.Explicit, Size = 20)]
        private struct Record {
            [FieldOffset(0)] public ushort Event;
            [FieldOffset(4)] public int Down;
            [FieldOffset(8)] public ushort Repeat;
            [FieldOffset(10)] public ushort Key;
            [FieldOffset(12)] public ushort Scan;
            [FieldOffset(14)] public ushort Code;
            [FieldOffset(16)] public uint Modifiers;
        }

        [DllImport("kernel32.dll")]
        private static extern IntPtr GetStdHandle(int which);
        [DllImport("kernel32.dll")]
        private static extern uint GetConsoleProcessList([Out] uint[] ids, uint count);
        [DllImport("kernel32.dll", ExactSpelling = true)]
        private static extern bool PeekConsoleInputW(IntPtr input, [Out] Record[] records, uint count, out uint read);
        [DllImport("kernel32.dll", ExactSpelling = true)]
        private static extern bool ReadConsoleInputW(IntPtr input, [Out] Record[] records, uint count, out uint read);

        // Only the synthetic, unmodified VT key-down stream, never a real
        // Escape keystroke or the similar-looking text rendered by the editor.
        private static int Next(Record[] records, int end, ref int pos) {
            if (pos >= end) return -1;
            Record r = records[pos++];
            return r.Event == 1 && r.Down == 1 && r.Repeat == 1 && r.Key == 0 &&
                   r.Scan == 0 && r.Modifiers == 0 ? (int)r.Code : -1;
        }

        private static bool Report(Record[] records, int end, ref int pos) {
            if (Next(records, end, ref pos) != 27 || Next(records, end, ref pos) != '[' ||
                Next(records, end, ref pos) != '<') return false;
            int button = 0;
            for (int field = 0; field < 3; field++) {
                int ch = Next(records, end, ref pos);
                if (ch < '0' || ch > '9' || (field > 0 && ch == '0')) return false;
                int value = ch - '0';
                while ((ch = Next(records, end, ref pos)) >= '0' && ch <= '9') {
                    if (value == 0) return false;
                    value = value * 10 + ch - '0';
                    if (value > 65535) return false;
                }
                if (field == 0) {
                    button = value & ~28; // Remove Shift, Alt and Ctrl.
                    if (!(button <= 2 || (button >= 32 && button <= 35) ||
                          button == 64 || button == 65)) return false;
                }
                if (field == 2) return ch == 'M' || (ch == 'm' && button <= 2);
                if (ch != ';') return false;
            }
            return false;
        }

        public static void DiscardPrefix() {
            // The foreground command has returned and the editor has not
            // started. Do not compete with another attached console client.
            if (GetConsoleProcessList(new uint[2], 2) != 1) { Console.Write(" another client present "); return; }
            IntPtr input = GetStdHandle(-10);
            Record[] records = new Record[512];
            for (int batch = 0; batch < 16; batch++) {
                uint count;
                if (!PeekConsoleInputW(input, records, (uint)records.Length, out count)) return;
                int pos = 0, complete = 0;
                while (Report(records, (int)count, ref pos)) complete = pos;
                if (complete == 0) {
                    Console.Write(" stop "+count+" pos="+pos);
                    for(int i=0; i<Math.Min((int)count,60); ++i) {
                        Record r = records[i];
                        Console.Write(" "+r.Event+":"+r.Down+":"+r.Repeat+":"+r.Key+":"+r.Scan+":"+r.Code+":"+r.Modifiers);
                    }
                    return;
                }
                Console.Write(" consuming="+complete+"/"+count);
                uint taken;
                if (!ReadConsoleInputW(input, records, (uint)complete, out taken) || taken != complete) return;
                if (count < records.Length) return;
            }
        }
    }
}
'@
        }
        [Pebrel.ConsoleMouseReturn]::DiscardPrefix()
    } catch {
        [Console]::Write(' probe failure: '+$_.Exception.GetType().Name)
    }
}
