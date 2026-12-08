from pathlib import Path
import json,sys
root=Path.cwd();out=Path(sys.argv[1]);out.mkdir(parents=True,exist_ok=True)
a=(root/'pebrel_app/src/ai_agents.rs').read_text(encoding="utf-8");a=a[a.index('#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]'):a.index('    /// Resolve an agent from a submitted shell command')];(out/'agents.rs').write_text(a+'}\n',encoding='utf-8')
r=(root/'pebrel_app/src/runtime_api.rs').read_text(encoding="utf-8");r=r[r.index('pub enum RuntimeKey {'):r.index('#[derive(Debug)]\npub struct RuntimeDispatch')];r=r.replace('pub enum RuntimeKey {','#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum RuntimeKey {');r=r.replace('Serialize, Deserialize, ','');r='\n'.join(l for l in r.splitlines() if not l.strip().startswith('#[serde'));(out/'runtime.rs').write_text(r,encoding='utf-8')
i=(root/'pebrel_app/src/input/terminal_input.rs').read_text(encoding="utf-8");i='\n'.join(l for l in i.splitlines() if not l.startswith('//!'));(out/'input.rs').write_text(i,encoding='utf-8')
(out/'src').mkdir(exist_ok=True);(out/'src/main.rs').write_text((root/'scripts/issue1189_native_probe.rs').read_text(encoding="utf-8"),encoding='utf-8')
(out/'Cargo.toml').write_text('[package]\nname="issue1189-native-probe"\nversion="0.1.0"\nedition="2024"\n[dependencies]\npebrel_terminal={path='+json.dumps(str(root/'pebrel_terminal'))+'}\nwinit={path='+json.dumps(str(root/'third_party/winit-0.30.13'))+',default-features=false,features=["rwh_06","serde"]}\nbitflags="2.4"\nwindows-sys={version="0.59.0",features=["Win32_System_Console","Win32_UI_Input_KeyboardAndMouse"]}\n')
