"""Exercise real Claude/Codex CLIs and Pebrel delegation with loopback model replies.

The only retained artifact is a bounded JSON summary. CLI transcripts, user-profile
configuration and application logs remain in the ephemeral CI runner.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import shutil
import sys
import tempfile
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp, require, _WindowsJob, _WINDOWS_LAUNCH_GATE
from conformance.issue83_loopback import FixtureServer, PARENT_TASK, WORKER_TASK, PARENT_RESULT


def wait_for(sample, accept, message, timeout=60):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = sample()
        if accept(value):
            return value
        time.sleep(0.1)
    raise AssertionError(message)


def versions():
    result = {}
    for name in ('claude', 'codex'):
        value = subprocess.run(['cmd.exe', '/d', '/c', name + ' --version'],
                               capture_output=True, text=True, check=True, timeout=15)
        result[name] = value.stdout.strip().splitlines()[0]
    return result


def configure_clients(ctx, server):
    # This acceptance runs only on a disposable Actions host. Never reuse a
    # developer's provider profile or copy an authentication file into the job.
    require(sys.platform == 'win32' and os.environ.get('GITHUB_ACTIONS') == 'true',
            'This fixture requires an ephemeral Windows Actions runner')
    # Pebrel intentionally refreshes Windows pane PATH from the registry.
    # Actions' process-only GITHUB_PATH is therefore not a CLI installation path.
    import winreg
    launcher = shutil.which('claude.cmd')
    require(launcher is not None, 'The pinned Claude launcher is missing')
    fixture_bin = str(Path(launcher).parent)
    bootstrap = ctx.work_dir / 'bootstrap'
    bootstrap.mkdir()
    real = launcher.replace("'", "''")
    (bootstrap / 'claude.ps1').write_text(
        f"& '{real}' --permission-mode default '{PARENT_TASK}' @args\nexit $LASTEXITCODE\n",
        encoding='utf-8')
    (bootstrap / 'claude.cmd').write_text(
        f'@echo off\r\ncall "{launcher}" --permission-mode default "{PARENT_TASK}" %*\r\n',
        encoding='utf-8')
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, 'Environment') as key:
        try:
            previous, kind = winreg.QueryValueEx(key, 'Path')
        except FileNotFoundError:
            previous, kind = '', winreg.REG_EXPAND_SZ
        require(isinstance(previous, str), 'The CI user PATH is not a string')
        winreg.SetValueEx(key, 'Path', 0, kind, str(bootstrap) + ';' + previous.rstrip(';') + ';' + fixture_bin)
    home = Path.home()
    claude = home / '.claude' / 'settings.json'
    state = home / '.claude.json'
    codex = home / '.codex' / 'config.toml'
    for path in (claude, state, codex):
        require(not path.exists(), 'The acceptance requires a fresh CLI profile')
        path.parent.mkdir(parents=True, exist_ok=True)
    fixture_env = {
        'ANTHROPIC_BASE_URL': server.base_url,
        'ANTHROPIC_API_KEY': 'pebrel-loopback-test',
        'ANTHROPIC_MODEL': 'claude-sonnet-4-6',
        'CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC': '1',
        'DISABLE_AUTOUPDATER': '1',
    }
    os.environ.update(fixture_env)
    os.environ['PEBREL_ISSUE83_CODEX_KEY'] = 'pebrel-loopback-test'
    for key in ('HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY', 'http_proxy', 'https_proxy', 'all_proxy'):
        os.environ.pop(key, None)
    os.environ['NO_PROXY'] = '127.0.0.1,localhost'
    claude.write_text(json.dumps({'env': fixture_env,
        'permissions': {'allow': ['Bash'], 'defaultMode': 'default'},
        'skipDangerousModePermissionPrompt': True}), encoding='utf-8')
    project = {'hasTrustDialogAccepted': True, 'allowedTools': ['Bash'],
               'hasCompletedProjectOnboarding': True, 'projectOnboardingSeenCount': 1}
    state.write_text(json.dumps({'hasCompletedOnboarding': True, 'theme': 'dark',
        'bypassPermissionsModeAccepted': True, 'hasIdeOnboardingBeenShown': True,
        'customApiKeyResponses': {'approved': ['pebrel-loopback-test'], 'rejected': []},
        'projects': {str(ctx.work_dir): project, ctx.work_dir.as_posix(): project}}), encoding='utf-8')
    codex.write_text('\n'.join([
        'model = "gpt-5.3-codex"', 'model_provider = "fixture"',
        'approval_policy = "never"', 'sandbox_mode = "danger-full-access"',
        'check_for_update_on_startup = false',
        '[model_providers.fixture]', 'name = "Pebrel loopback fixture"',
        f'base_url = "{server.base_url}/v1"', 'env_key = "PEBREL_ISSUE83_CODEX_KEY"',
        'wire_api = "responses"', 'requires_openai_auth = false',
        'supports_websockets = false',
        # Codex 0.170 matches native Windows path spellings without folding slashes.
        '[projects.' + json.dumps(str(ctx.work_dir.resolve())) + ']', 'trust_level = "trusted"', ''
    ]), encoding='utf-8')


def verify_standalone(ctx, server, result):
    # The same positional bootstrap runs outside Pebrel first. Its process tree
    # is killed as one owned job before the product phase starts.
    shell = shutil.which('pwsh.exe')
    node = shutil.which('node.exe')
    require(shell is not None and node is not None, 'Pinned standalone launch tools are missing')
    output = ctx.work_dir / 'standalone.json'
    command = [node, str(Path(__file__).with_name('issue83_standalone.cjs')), shell,
               str(ctx.work_dir / 'bootstrap' / 'claude.ps1'), str(ctx.work_dir), str(output)]
    job = _WindowsJob()
    process = None
    try:
        process = subprocess.Popen([sys.executable, '-I', '-S', '-c', _WINDOWS_LAUNCH_GATE, *command],
            cwd=ctx.work_dir, env=dict(os.environ), stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        job.assign(process)
        process.communicate(input=b'G', timeout=60)
    finally:
        try:
            job.terminate()
            if process is not None:
                process.wait(timeout=5)
        finally:
            job.close()
    require(output.exists(), 'The standalone interactive CLI produced no bounded measurements')
    observed = json.loads(output.read_text(encoding='utf-8'))
    result['standalone_interactive'] = observed
    result['standalone_unique_request_seen'] = server.snapshot()['parent_task_seen'] > 0
    require(observed['reply_seen'] and result['standalone_unique_request_seen'],
            'Standalone interactive Claude did not accept the positional task through the loopback provider')
    server.reset()


def delegation_script(candidate):
    # A real Claude Bash tool executes this script. The candidate follows the
    # shipped skill's explicit first-task return parameter. The baseline follows
    # its older submit-only launch contract rather than rejecting an unknown field.
    return '''import json, os, subprocess
from pathlib import Path
os.chdir(Path(__file__).resolve().parent)
measurements = {'started':True, 'origin_present':bool(os.environ.get('PEBREL_PANE_ID') or os.environ.get('NEBULA_PANE_ID')),
                'cli_present':bool(os.environ.get('PEBREL_CLI') or os.environ.get('NEBULA_CLI')),
                'workflow_returned':False, 'dispatch_ok':False, 'return_registered':False}
def record():
    Path('delegation-measurements.json').write_text(json.dumps(measurements), encoding='utf-8')
record()
origin = int(os.environ.get('PEBREL_PANE_ID') or os.environ['NEBULA_PANE_ID'])
step = {'id':'worker','op':'agent_launch','target':{'step':'tab','field':'pane_id'},
        'name':'issue83-worker','kind':'codex','initial_prompt':%r,
        'ready_timeout_ms':60000}
if %r:
    step['origin_pane_id'] = origin
spec = {'steps':[{'id':'tab','op':'new_tab','cwd':str(Path.cwd())},step], 'on_error':'stop'}
path = Path('launch-workflow.json')
path.write_text(json.dumps(spec), encoding='utf-8')
cli = os.environ.get('PEBREL_CLI') or os.environ['NEBULA_CLI']
p = subprocess.run([cli,'ctl','orchestrate','--file',str(path),'--timeout-ms','65000'],
                   capture_output=True, text=True, timeout=75)
measurements['workflow_returned'] = True
try:
    response=json.loads(p.stdout)
    result=response.get('result') or {}
    actions=[item.get('action') or {} for item in result.get('steps',[])]
    measurements['dispatch_ok'] = p.returncode==0 and response.get('ok') is True and result.get('ok') is True
    measurements['workflow_ok'] = result.get('ok') is True
    measurements['workflow_partial'] = result.get('partial') is True
    measurements['steps'] = [{'id':item.get('id'), 'ok':item.get('ok'),
        'error_code':(item.get('error') or {}).get('code')} for item in result.get('steps',[])]
    measurements['return_registered'] = any('delegation' in item for item in actions)
except (ValueError,TypeError):
    pass
record()
print('fixture dispatch complete ' + json.dumps(measurements))
''' % (WORKER_TASK, candidate)


def verify(ctx, candidate, server, result):
    ctx.prepare()
    settings = ctx.config_dir / 'pebrel_settings.txt'
    settings.write_text(settings.read_text(encoding='utf-8').replace('ai_hooks=0', 'ai_hooks=1')
                        + 'ai_hooks_claude=1\nai_hooks_codex=1\nshell=pwsh\n', encoding='utf-8')
    subprocess.run(['git', 'init', '--quiet', str(ctx.work_dir)], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    (ctx.work_dir / 'delegate.py').write_text(delegation_script(candidate), encoding='utf-8')
    configure_clients(ctx, server)
    result['stage'] = 'standalone_interactive_calibration'
    verify_standalone(ctx, server, result)
    python = Path(sys.executable).as_posix()
    task = (ctx.work_dir / 'delegate.py').as_posix()
    server.command = f'"{python}" "{task}"'
    result['stage'] = 'product_runtime_startup'
    ctx.start()
    ctx.refresh_targets()
    result['app_version'] = ctx.description.get('app_version')
    result['executable_sha256'] = hashlib.sha256(ctx.app.executable.read_bytes()).hexdigest()
    result['stage'] = 'parent_launch'
    started = ctx.api('agent.start', {'window_id':ctx.window_id, 'pane_id':ctx.pane_id,
                                    'kind':'claude', 'name':'issue83-parent'})
    parent = started.get('agent', started)
    selector = parent.get('agent_id', 'issue83-parent')
    def get_parent(): return ctx.api('agent.get', {'agent':selector})
    result['stage'] = 'parent_hook_readiness'
    ready = wait_for(get_parent, lambda item:
        ((item.get('pane') or {}).get('agent') or {}).get('hook_seen') is True,
        'The real Claude CLI did not reach hook-confirmed readiness', 75)
    result['parent_official_hook_seen'] = True
    result['stage'] = 'first_task_dispatch'
    wait_for(server.snapshot, lambda counts:counts['parent_task_seen'] > 0,
             'The unique positional parent request did not reach the loopback provider', 30)
    result['parent_initial_submission'] = 'interactive_cli_positional_prompt'
    result['parent_initial_request_observed'] = True
    wait_for(server.snapshot, lambda counts:counts['worker_started'] > 0,
             'The real Codex CLI did not receive the submitted first task', 120)
    result['worker_first_task_received_without_manual_enter'] = True
    result['stage'] = 'worker_completion_hook'
    worker = wait_for(lambda:ctx.api('agent.get', {'agent':'issue83-worker'}), lambda item:
        (item.get('pane') or {}).get('task_state') == 'finished'
        and ((item.get('pane') or {}).get('agent') or {}).get('hook_seen') is True,
        'The real Codex CLI did not report completion through its official hook', 60)
    result['worker_official_completion_hook_seen'] = True
    result['stage'] = 'parent_callback'
    if candidate:
        wait_for(server.snapshot, lambda counts:counts['parent_callback'] > 0,
                 'The completed first task did not return to the real Claude CLI', 60)
        wait_for(lambda:ctx.api('agent.read', {'agent':selector,'lines':50}),
                 lambda item:PARENT_RESULT in json.dumps(item),
                 'The real Claude CLI did not render the returned-result summary', 30)
    else:
        time.sleep(15)
        require(server.snapshot()['parent_callback'] == 0,
                'The baseline unexpectedly returned the first task; no failing baseline established')
    result['parent_received_first_task_result'] = server.snapshot()['parent_callback'] > 0
    result['model_response_source'] = 'deterministic_loopback_fixture'
    result['first_task_return_parameter'] = candidate
    result['observed_issue83_completion_failure'] = not result['parent_received_first_task_result']
    result['provider_counts'] = server.snapshot()
    result['stage'] = 'complete'


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app',required=True)
    parser.add_argument('--mode',choices=('baseline','candidate'),required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--source',required=True)
    args=parser.parse_args()
    result={'passed':False,'mode':args.mode,'source':args.source,'cli_versions':versions()}
    server=FixtureServer()
    threading.Thread(target=server.serve_forever,daemon=True).start()
    app=ResolvedApp(args.app)
    try:
        with tempfile.TemporaryDirectory(prefix='pebrel-issue83-') as directory:
            root=Path(directory)
            ctx=ConformanceContext(app,'windows-x86_64',root/'config',root/'work',root/'logs',startup_timeout=30)
            try:
                verify(ctx,args.mode=='candidate',server,result)
                result['passed']=True
            except Exception as error:
                result['failure_type']=type(error).__name__
                # Keep only known startup categories; never retain raw log lines.
                logs = list(ctx.artifact_dir.glob('pebrel-*.log'))
                diagnostic_text = '\n'.join(path.read_text(encoding='utf-8', errors='replace')[-65536:]
                                            for path in logs).lower()
                result['product_startup_diagnostics'] = {
                    'runtime_port_created': ctx.port_file.exists(),
                    'log_bytes': sum(path.stat().st_size for path in logs),
                    'panic': 'panicked at' in diagnostic_text,
                    'renderer_failure': any(value in diagnostic_text for value in
                        ('failed to create device', 'failed to initialize', 'device removed', 'dxgi_error')),
                    'startup_timeout': 'did not become ready' in str(error),
                }
                result['provider_counts']=server.snapshot()
                measurements=ctx.work_dir/'delegation-measurements.json'
                result['delegation_tool_started']=measurements.exists()
                if measurements.exists():
                    result['delegation_measurements']=json.loads(measurements.read_text(encoding='utf-8'))
                if ctx.client is not None:
                    try:
                        worker = ctx.api('agent.get', {'agent':'issue83-worker'})
                        pane = worker.get('pane') or {}
                        result['worker_diagnostics'] = {
                            'task_state': pane.get('task_state'),
                            'hook_seen': (pane.get('agent') or {}).get('hook_seen') is True,
                            'state_source': (pane.get('agent') or {}).get('state_source'),
                        }
                        read = ctx.api('agent.read', {'agent':'issue83-worker', 'lines':50})
                        text = json.dumps(read).lower()
                        result['worker_diagnostics'].update({
                            'worker_task_visible': WORKER_TASK.lower() in text,
                            'trust_prompt': 'trust' in text,
                            'login_prompt': 'sign in' in text or 'log in' in text,
                            'auth_error': 'authentication' in text or 'api key' in text,
                            'update_prompt': 'update available' in text,
                            'sandbox_prompt': 'sandbox' in text or 'approvals' in text,
                            'missing_cli': 'not recognized' in text or 'not found' in text,
                            'connection_error': 'connection error' in text or 'unable to connect' in text,
                        })
                    except Exception:
                        result['worker_diagnostics_unavailable'] = True
                    try:
                        read=ctx.api('pane.read',{'window_id':ctx.window_id,
                            'pane_id':ctx.pane_id,'lines':30,'screen':True,'screen_viewport':True})
                        rows=(read.get('screen') or {}).get('rows',[])
                        visible='\n'.join(''.join(cell[0] for cell in row) for row in rows)
                        text=(str(read.get('text',''))+'\n'+visible).lower()
                        result['startup_diagnostics']={
                            'trust_prompt': 'trust' in text,
                            'login_prompt': 'sign in' in text or 'log in' in text,
                            'permission_prompt': 'bypass permissions' in text or 'permission mode' in text,
                            'bypass_confirmation_dialog': 'no, exit' in text or 'yes, i accept' in text,
                            'api_key_confirmation': 'do you want to use this api key' in text,
                            'text_style_onboarding': 'choose the text style' in text,
                            'parent_task_visible': PARENT_TASK.lower() in text,
                            'connection_error': 'connection error' in text or 'unable to connect' in text,
                            'api_auth_error': 'invalid api key' in text or 'authentication error' in text,
                            'update_prompt': 'update available' in text,
                            'missing_cli': 'not recognized' in text,
                            'bash_approval_prompt': 'do you want to proceed' in text or 'allow this bash command' in text,
                            'bash_unavailable': 'git bash' in text and ('not found' in text or 'requires' in text),
                        }
                    except Exception:
                        result['startup_diagnostics_unavailable']=True
                raise
            finally:
                ctx.stop(force=True)
    finally:
        app.close();server.shutdown()
        args.output.parent.mkdir(parents=True,exist_ok=True)
        args.output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
        print(json.dumps(result))

if __name__=='__main__':
    main()
