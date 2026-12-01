"""Loopback Responses API for an isolated, unmodified Codex CLI."""
import http.server
import json
import os
import subprocess
from pathlib import Path
import threading
import time


class Peer(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args): pass

    def do_GET(self):
        data = json.dumps({'data':[{'id':'gpt-5.3-codex','object':'model'}]}).encode()
        self.send_response(200); self.send_header('Content-Type','application/json')
        self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)

    def do_POST(self):
        length = int(self.headers.get('Content-Length','0'))
        if length > 8_000_000 or not self.path.split('?')[0].endswith('/responses'):
            self.send_error(400); return
        self.server.post_seen.set()
        request=self.rfile.read(length)
        if self.headers.get('Content-Encoding')=='zstd':
            request=subprocess.check_output(['zstd','-dqc'],input=request,timeout=10)
        # Only this known marker is observed. Do not persist request bodies.
        if b'qa-fixture-message' in request: self.server.received.set()
        msg={'id':'msg_qa','type':'message','role':'assistant','status':'completed','content':[{'type':'output_text','text':'Local fixture response.','annotations':[]}]}
        resp={'id':'resp_qa','object':'response','created_at':int(time.time()),'status':'completed','model':'gpt-5.3-codex','output':[msg],'usage':{'input_tokens':3,'output_tokens':4,'total_tokens':7}}
        events=[('response.created',{'response':dict(resp,status='in_progress',output=[])}),('response.output_item.added',{'output_index':0,'item':dict(msg,status='in_progress',content=[])}),('response.output_text.delta',{'item_id':'msg_qa','output_index':0,'content_index':0,'delta':'Local fixture response.'}),('response.output_item.done',{'output_index':0,'item':msg}),('response.completed',{'response':resp})]
        data=''.join(f'event: {k}\ndata: {json.dumps({"type":k,**v})}\n\n' for k,v in events).encode()
        self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)


def configure(work, home):
    peer=http.server.ThreadingHTTPServer(('127.0.0.1',0),Peer);peer.received=threading.Event()
    peer.post_seen=threading.Event()
    threading.Thread(target=peer.serve_forever,daemon=True).start()
    home.mkdir()
    (home.parent/'.config').mkdir(exist_ok=True)
    (home/'config.toml').write_text('model="gpt-5.3-codex"\nmodel_provider="fixture"\napproval_policy="never"\nsandbox_mode="read-only"\n'
        '[features]\nhooks=true\n[model_providers.fixture]\nname="Local QA"\nwire_api="responses"\nrequires_openai_auth=false\nsupports_websockets=false\n'
        f'base_url="http://127.0.0.1:{peer.server_port}/v1"\n'
        f'[projects.{json.dumps(str(work))}]\ntrust_level="trusted"\n')
    (home/'qa-work.config.toml').write_text('model_provider="fixture"\nmodel="gpt-5.3-codex"\n')
    return peer


def record_and_exec(trace, argv):
    try: foreground=os.isatty(0) and os.tcgetpgrp(0)==os.getpgrp()
    except OSError: foreground=False
    with Path(trace).open('a') as f: f.write(json.dumps({'pid':os.getpid(),'argv':argv,'foreground':foreground})+'\n')
    program=os.environ['REAL_CODEX']
    os.execv(program,[program,*argv])
