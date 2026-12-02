$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Principal;

public static class HookIntegrityProbe {
    [StructLayout(LayoutKind.Sequential)] struct SidAttributes { public IntPtr Sid; public uint Attributes; }
    [StructLayout(LayoutKind.Sequential)] struct MandatoryLabel { public SidAttributes Label; }
    [StructLayout(LayoutKind.Sequential)] struct SecurityAttributes { public uint Length; public IntPtr Descriptor; public int Inherit; }
    [StructLayout(LayoutKind.Sequential)] struct Overlapped { public UIntPtr Internal, InternalHigh; public uint Offset, OffsetHigh; public IntPtr Event; }
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr h);
    [DllImport("advapi32.dll", SetLastError=true)] static extern bool OpenProcessToken(IntPtr p, uint access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError=true)] static extern bool DuplicateTokenEx(IntPtr token, uint access, IntPtr attrs, int level, int type, out IntPtr copy);
    [DllImport("advapi32.dll", SetLastError=true)] static extern bool SetTokenInformation(IntPtr token, int kind, ref MandatoryLabel value, uint length);
    [DllImport("advapi32.dll", SetLastError=true)] static extern bool GetTokenInformation(IntPtr token, int kind, IntPtr value, uint length, out uint used);
    [DllImport("advapi32.dll", SetLastError=true)] static extern bool SetThreadToken(IntPtr thread, IntPtr token);
    [DllImport("advapi32.dll", SetLastError=true)] static extern bool RevertToSelf();
    [DllImport("advapi32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool ConvertStringSidToSid(string sid, out IntPtr result);
    [DllImport("advapi32.dll")] static extern uint GetLengthSid(IntPtr sid);
    [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr sid, uint index);
    [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);
    [DllImport("advapi32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool ConvertStringSecurityDescriptorToSecurityDescriptor(string sddl, uint revision, out IntPtr value, out uint size);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateNamedPipe(string name, uint mode, uint pipeMode, uint count, uint output, uint input, uint timeout, IntPtr attrs);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateFile(string name, uint access, uint share, IntPtr attrs, uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool WriteFile(IntPtr h, byte[] data, uint length, out uint written, IntPtr overlap);
    [DllImport("kernel32.dll", SetLastError=true, EntryPoint="WriteFile")] static extern bool WriteFileAsync(IntPtr h, byte[] data, uint length, out uint written, ref Overlapped overlap);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadFile(IntPtr h, byte[] data, uint length, out uint read, ref Overlapped overlap);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateEvent(IntPtr attr, bool manual, bool initial, string name);
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint WaitForSingleObject(IntPtr h, uint timeout);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetOverlappedResult(IntPtr h, ref Overlapped overlap, out uint read, bool wait);
    static readonly IntPtr Invalid = new IntPtr(-1);
    static void Check(bool ok,[System.Runtime.CompilerServices.CallerLineNumber] int line=0) {
        if(!ok){int error=Marshal.GetLastWin32Error();throw new Win32Exception(error,"Native probe line "+line+": "+new Win32Exception(error).Message);}
    }
    static uint Integrity(IntPtr token) {
        uint needed; GetTokenInformation(token,25,IntPtr.Zero,0,out needed);
        IntPtr buffer=Marshal.AllocHGlobal((int)needed);
        try {
            Check(GetTokenInformation(token,25,buffer,needed,out needed));
            var label=Marshal.PtrToStructure<MandatoryLabel>(buffer);
            byte count=Marshal.ReadByte(GetSidSubAuthorityCount(label.Label.Sid));
            return (uint)Marshal.ReadInt32(GetSidSubAuthority(label.Label.Sid,(uint)(count-1)));
        } finally { Marshal.FreeHGlobal(buffer); }
    }
    static IntPtr LowToken(out uint original, out uint low) {
        IntPtr token, copy=IntPtr.Zero, sid=IntPtr.Zero;
        Check(OpenProcessToken(GetCurrentProcess(),0x000A,out token));
        try {
            original=Integrity(token);
            Check(DuplicateTokenEx(token,0x008C,IntPtr.Zero,2,2,out copy));
            Check(ConvertStringSidToSid("S-1-16-4096",out sid));
            var value=new MandatoryLabel { Label=new SidAttributes { Sid=sid,Attributes=0x20 } };
            Check(SetTokenInformation(copy,25,ref value,(uint)Marshal.SizeOf<MandatoryLabel>()+GetLengthSid(sid)));
            low=Integrity(copy);
            if (low!=4096 || original<8192) throw new Exception("Unexpected test token integrity");
            return copy;
        } catch { if(copy!=IntPtr.Zero) CloseHandle(copy); throw; }
        finally { if(sid!=IntPtr.Zero) LocalFree(sid); CloseHandle(token); }
    }
    static int Client(string name, IntPtr token, uint access=0x40000000) {
        IntPtr h=Invalid; bool impersonated=false;
        try {
            if (token!=IntPtr.Zero) { Check(SetThreadToken(IntPtr.Zero,token)); impersonated=true; }
            h=CreateFile(name,access,0,IntPtr.Zero,3,0,IntPtr.Zero);
            if(h==Invalid) return Marshal.GetLastWin32Error();
            uint n; Check(WriteFile(h,new byte[]{0x51},1,out n,IntPtr.Zero));
            if(n!=1) throw new Exception("short write");
            return 0;
        } finally { if(h!=Invalid) CloseHandle(h); if(impersonated) Check(RevertToSelf()); }
    }
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool SetKernelObjectSecurity(IntPtr handle,uint info,IntPtr descriptor);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool DisconnectNamedPipe(IntPtr pipe);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool ConnectNamedPipe(IntPtr pipe,ref Overlapped overlap);
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool GetSecurityDescriptorDacl(IntPtr sd,out bool present,out IntPtr acl,out bool defaulted);
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool GetSecurityDescriptorSacl(IntPtr sd,out bool present,out IntPtr acl,out bool defaulted);
    [DllImport("advapi32.dll")] static extern uint SetSecurityInfo(IntPtr handle,int type,uint info,IntPtr owner,IntPtr group,IntPtr dacl,IntPtr sacl);
    static void LockPipe(IntPtr handle,IntPtr descriptor) {
        bool present,defaulted;IntPtr dacl,sacl;
        Check(GetSecurityDescriptorDacl(descriptor,out present,out dacl,out defaulted));Check(present);
        Check(GetSecurityDescriptorSacl(descriptor,out present,out sacl,out defaulted));Check(present);
        uint error=SetSecurityInfo(handle,6,0x80000014,IntPtr.Zero,IntPtr.Zero,dacl,sacl);
        if(error!=0)throw new Win32Exception((int)error,"SetSecurityInfo for locked pool returned "+error);
    }
    static object PoolProbe(IntPtr token,string aclSid) {
        string name=@"\\.\pipe\pebrel-integrity-pool-"+Guid.NewGuid();
        IntPtr descriptor=IntPtr.Zero;uint size;
        Check(ConvertStringSecurityDescriptorToSecurityDescriptor("D:P(A;;GA;;;SY)(A;;0x00100002;;;"+aclSid+")(A;;RC;;;OW)S:(ML;;NW;;;LW)",1,out descriptor,out size));
        IntPtr first=Invalid,second=Invalid;
        try {
            first=CreateNamedPipe(name,0x400C0001,0x08,8,0,65536,0,IntPtr.Zero);Check(first!=Invalid);
            second=CreateNamedPipe(name,0x40040001,0x08,8,0,65536,0,IntPtr.Zero);Check(second!=Invalid);
            LockPipe(first,descriptor);LockPipe(second,descriptor);
            int writeDac=OpenOnly(name,token,0x40000),writeOwner=OpenOnly(name,token,0x80000),read=OpenOnly(name,token,0x80000000);
            if(writeDac==0 || writeOwner==0 || read==0)throw new Exception("locked pool allowed security ownership or read");
            int lowWrite=Client(name,token,0x100002);if(lowWrite!=0)throw new Exception("locked pool write denied: "+lowWrite);ReadByte(first);
            Check(Client(name,IntPtr.Zero,0x100002)==0);ReadByte(second);
            Check(DisconnectNamedPipe(first));
            var overlap=new Overlapped { Event=CreateEvent(IntPtr.Zero,true,false,null) };Check(overlap.Event!=IntPtr.Zero);
            try {
                if(!ConnectNamedPipe(first,ref overlap)) { int error=Marshal.GetLastWin32Error();if(error!=997)throw new Win32Exception(error); }
                Check(Client(name,token,0x100002)==0);
                if(WaitForSingleObject(overlap.Event,3000)!=0)throw new Exception("rearm connect timed out");
                uint count;Check(GetOverlappedResult(first,ref overlap,out count,false));ReadByte(first);
            } finally { CloseHandle(overlap.Event); }
            return new { lowWriteDelivered=true,hostWriteDelivered=true,rearmedLowWriteDelivered=true,lowWriteDacError=writeDac,lowWriteOwnerError=writeOwner,lowReadError=read };
        } finally { if(first!=Invalid)CloseHandle(first);if(second!=Invalid)CloseHandle(second);LocalFree(descriptor); }
    }
    static int OpenOnly(string name, IntPtr token, uint access) {
        IntPtr handle=Invalid;Check(SetThreadToken(IntPtr.Zero,token));
        try { handle=CreateFile(name,access,0,IntPtr.Zero,3,0,IntPtr.Zero);return handle==Invalid ? Marshal.GetLastWin32Error() : 0; }
        finally { if(handle!=Invalid)CloseHandle(handle);Check(RevertToSelf()); }
    }
    static int AsyncDataClient(string name,IntPtr token) {
        IntPtr handle=Invalid;var overlap=new Overlapped();Check(SetThreadToken(IntPtr.Zero,token));
        try {
            handle=CreateFile(name,0x2,0,IntPtr.Zero,3,0x40000000,IntPtr.Zero);
            if(handle==Invalid)return Marshal.GetLastWin32Error();
            overlap.Event=CreateEvent(IntPtr.Zero,true,false,null);Check(overlap.Event!=IntPtr.Zero);
            uint count;byte[] bytes=new byte[]{0x51};
            if(!WriteFileAsync(handle,bytes,1,out count,ref overlap)) {
                int error=Marshal.GetLastWin32Error();if(error!=997)return error;
                if(WaitForSingleObject(overlap.Event,3000)!=0)throw new Exception("async write timed out");
                Check(GetOverlappedResult(handle,ref overlap,out count,false));
            }
            if(count!=1)throw new Exception("short async write");return 0;
        } finally { if(handle!=Invalid)CloseHandle(handle);if(overlap.Event!=IntPtr.Zero)CloseHandle(overlap.Event);Check(RevertToSelf()); }
    }
    static object NarrowProbe(IntPtr token,string aclSid,uint original) {
        string label=original>=12288 ? "HI" : "ME";
        IntPtr descriptor=IntPtr.Zero,attrs=IntPtr.Zero;uint size;
        Check(ConvertStringSecurityDescriptorToSecurityDescriptor("D:P(A;;GA;;;SY)(A;;GRGW;;;"+aclSid+")(A;;RC;;;OW)S:(ML;;NRNX;;;"+label+")",1,out descriptor,out size));
        try {
            var sa=new SecurityAttributes { Length=(uint)Marshal.SizeOf<SecurityAttributes>(),Descriptor=descriptor,Inherit=0 };
            attrs=Marshal.AllocHGlobal(Marshal.SizeOf<SecurityAttributes>());Marshal.StructureToPtr(sa,attrs,false);
            string name=@"\\.\pipe\pebrel-integrity-narrow-"+Guid.NewGuid();
            IntPtr server=Pipe(name,attrs);
            try {
                bool additionalServer;IntPtr extra=Invalid;
                Check(SetThreadToken(IntPtr.Zero,token));
                try { extra=CreateNamedPipe(name,0x40000001,0x08,8,0,65536,0,attrs);additionalServer=extra!=Invalid; }
                finally { if(extra!=Invalid)CloseHandle(extra);Check(RevertToSelf()); }
                int writeDac=OpenOnly(name,token,0x40000);
                int writeOwner=OpenOnly(name,token,0x80000);
                int read=OpenOnly(name,token,0x80000000);
                if(additionalServer || writeDac==0 || writeOwner==0 || read==0)throw new Exception("narrow descriptor allowed server or security ownership");
                int write=AsyncDataClient(name,token);if(write!=0)throw new Exception("Async narrow write-data client was denied: "+write);ReadByte(server);
                return new { scopedDataWrite=write==0,lowServerAllowed=additionalServer,lowWriteDacError=writeDac,lowWriteOwnerError=writeOwner,lowReadError=read };
            } finally { CloseHandle(server); }
        } finally { if(attrs!=IntPtr.Zero)Marshal.FreeHGlobal(attrs);LocalFree(descriptor); }
    }
    static void ReadByte(IntPtr pipe) {
        var overlap=new Overlapped { Event=CreateEvent(IntPtr.Zero,true,false,null) };
        Check(overlap.Event!=IntPtr.Zero);
        try {
            byte[] bytes=new byte[1]; uint count;
            if(!ReadFile(pipe,bytes,1,out count,ref overlap)) {
                int error=Marshal.GetLastWin32Error();
                if(error!=997) throw new Win32Exception(error);
                if(WaitForSingleObject(overlap.Event,3000)!=0) throw new Exception("read timed out");
                Check(GetOverlappedResult(pipe,ref overlap,out count,false));
            }
            if(count!=1 || bytes[0]!=0x51) throw new Exception("unexpected bytes");
        } finally { CloseHandle(overlap.Event); }
    }
    static IntPtr Pipe(string name, IntPtr attrs) {
        IntPtr handle=CreateNamedPipe(name,0x40000001,0x08,8,0,65536,0,attrs);
        Check(handle!=Invalid); return handle;
    }
    public static object Run() {
        uint original,low; IntPtr token=LowToken(out original,out low);
        IntPtr descriptor=IntPtr.Zero,attr=IntPtr.Zero;
        try {
            string logon=WindowsIdentity.GetCurrent().Groups.Select(s=>s.Value).SingleOrDefault(s=>s.StartsWith("S-1-5-5-"));
            // Service runners may lack an interactive logon SID. This diagnostic
            // then explicitly tests user scoping; it is not a product fallback.
            string aclScope=logon==null ? "user-only-diagnostic" : "logon-session";
            string aclSid=logon ?? WindowsIdentity.GetCurrent().User.Value;
            uint size;
            Check(ConvertStringSecurityDescriptorToSecurityDescriptor("D:P(A;;GA;;;SY)(A;;GA;;;"+aclSid+")S:(ML;;NW;;;LW)",1,out descriptor,out size));
            var sa=new SecurityAttributes { Length=(uint)Marshal.SizeOf<SecurityAttributes>(),Descriptor=descriptor,Inherit=0 };
            attr=Marshal.AllocHGlobal(Marshal.SizeOf<SecurityAttributes>());Marshal.StructureToPtr(sa,attr,false);
            int oldError; bool medium=false,lowDelivered=false,extraInstance=false;
            string oldName=@"\\.\pipe\pebrel-integrity-old-"+Guid.NewGuid();
            IntPtr old=Pipe(oldName,IntPtr.Zero);
            try { oldError=Client(oldName,token); if(oldError!=5) throw new Exception("Expected default pipe access denied, got "+oldError); Check(Client(oldName,IntPtr.Zero)==0);ReadByte(old);medium=true; }
            finally { CloseHandle(old); }
            string labelName=@"\\.\pipe\pebrel-integrity-label-"+Guid.NewGuid();
            IntPtr candidate=Pipe(labelName,attr);
            try {
                Check(Client(labelName,token)==0);ReadByte(candidate);lowDelivered=true;
                IntPtr extra=Invalid;
                Check(SetThreadToken(IntPtr.Zero,token));
                try { extra=CreateNamedPipe(labelName,0x40000001,0x08,8,0,65536,0,attr);extraInstance=extra!=Invalid; }
                finally { if(extra!=Invalid)CloseHandle(extra);Check(RevertToSelf()); }
            } finally { CloseHandle(candidate); }
            var narrowed=PoolProbe(token,aclSid);
            return new { narrowed=narrowed, aclScope=aclScope, logonSidPresent=logon!=null, originalIntegrity=original, testIntegrity=low, defaultLowError=oldError, defaultMediumDelivered=medium, scopedLabelLowDelivered=lowDelivered, broadScopedAclAllowsLowServerInstance=extraInstance, productionChanged=false };
        } finally { CloseHandle(token);if(attr!=IntPtr.Zero)Marshal.FreeHGlobal(attr);if(descriptor!=IntPtr.Zero)LocalFree(descriptor); }
    }
}
'@
$report = [HookIntegrityProbe]::Run()
$report | ConvertTo-Json | Set-Content -Encoding utf8 integrity-result.json
$report | ConvertTo-Json
