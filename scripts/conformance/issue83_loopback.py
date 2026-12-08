"""Deterministic local model replies for real Claude/Codex CLI acceptance."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import threading

WORKER_TASK = 'PEBREL_ISSUE83_WORKER_TASK'
WORKER_RESULT = 'PEBREL_ISSUE83_WORKER_RESULT'
PARENT_TASK = 'PEBREL_ISSUE83_PARENT_TASK'
PARENT_RESULT = 'PEBREL_ISSUE83_PARENT_RECEIVED_RESULT'

class FixtureServer(ThreadingHTTPServer):
    daemon_threads = True
    def __init__(self, command=None):
        super().__init__(('127.0.0.1', 0), Handler)
        self.command = command
        self.counts = {'claude_requests':0,'parent_task_seen':0,'codex_requests':0,'worker_started':0,'parent_callback':0,'tool_requests':0,'tool_errors':0,'tool_permission_errors':0,'tool_missing_program_errors':0,'tool_dispatch_marker':0}
        self.lock = threading.Lock()
    @property
    def base_url(self): return f'http://127.0.0.1:{self.server_address[1]}'
    def increment(self, key):
        with self.lock:
            self.counts[key] += 1
            return self.counts[key]
    def reset(self):
        with self.lock:
            self.counts = dict.fromkeys(self.counts, 0)
    def snapshot(self):
        with self.lock: return dict(self.counts)

class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *_): pass
    def reply(self, body, status=200):
        raw = json.dumps(body).encode()
        self.send_response(status); self.send_header('Content-Type','application/json')
        self.send_header('Content-Length',str(len(raw))); self.end_headers(); self.wfile.write(raw)
    def do_GET(self):
        self.reply({'data':[], 'models':[]})
    def do_POST(self):
        length = int(self.headers.get('Content-Length','0'))
        if not 0 < length < 8*1024*1024:
            self.reply({'error':'invalid fixture request size'},400); return
        body=json.loads(self.rfile.read(length))
        if self.path.split('?')[0].endswith('/count_tokens'):
            self.reply({'input_tokens':1}); return
        if self.path.split('?')[0].endswith('/responses'):
            self.codex(body); return
        if self.path.split('?')[0].endswith('/messages'):
            self.claude(body); return
        self.reply({'error':'unsupported fixture path'},404)
    def stream(self, events):
        raw=''.join(f'event: {event["type"]}\ndata: {json.dumps(event)}\n\n' for event in events).encode()
        self.send_response(200); self.send_header('Content-Type','text/event-stream')
        self.send_header('Content-Length',str(len(raw))); self.end_headers(); self.wfile.write(raw); self.wfile.flush()
    def codex(self, body):
        request_id = self.server.increment('codex_requests')
        task=WORKER_TASK in json.dumps(body.get('input'))
        if task: self.server.increment('worker_started')
        text=WORKER_RESULT if task else 'Fixture ready'
        item={'id':f'msg_fixture_{request_id}','type':'message','role':'assistant','status':'completed',
              'content':[{'type':'output_text','text':text,'annotations':[]}]}
        response={'id':f'resp_fixture_{request_id}','object':'response','status':'completed','model':body.get('model','fixture'),
                  'output':[item], 'usage':{'input_tokens':1,'output_tokens':1,'total_tokens':2}}
        if not body.get('stream'): self.reply(response); return
        events=[
            {'type':'response.created','response':{**response,'status':'in_progress','output':[]}},
            {'type':'response.output_item.added','output_index':0,'item':{**item,'status':'in_progress','content':[]}},
            {'type':'response.content_part.added','item_id':item['id'],'output_index':0,'content_index':0,'part':{'type':'output_text','text':'','annotations':[]}},
            {'type':'response.output_text.delta','item_id':item['id'],'output_index':0,'content_index':0,'delta':text},
            {'type':'response.output_text.done','item_id':item['id'],'output_index':0,'content_index':0,'text':text},
            {'type':'response.content_part.done','item_id':item['id'],'output_index':0,'content_index':0,'part':item['content'][0]},
            {'type':'response.output_item.done','output_index':0,'item':item},
            {'type':'response.completed','response':response},
        ]
        for i,event in enumerate(events): event['sequence_number']=i
        self.stream(events)
    def claude(self, body):
        request_id = self.server.increment('claude_requests')
        content=json.dumps(body.get('messages',[]))
        for message in body.get('messages',[]):
            for block in message.get('content',[]) if isinstance(message.get('content'),list) else []:
                if block.get('type')=='tool_result' and block.get('is_error'):
                    self.server.increment('tool_errors')
                    detail=json.dumps(block.get('content')).lower()
                    if 'permission' in detail or 'not allowed' in detail: self.server.increment('tool_permission_errors')
                    if 'not found' in detail or 'not recognized' in detail or 'no such' in detail: self.server.increment('tool_missing_program_errors')
                if block.get('type')=='tool_result' and 'fixture dispatch complete' in json.dumps(block.get('content')):
                    self.server.increment('tool_dispatch_marker')
        if PARENT_TASK in content and any(tool.get('name') == 'Bash' for tool in body.get('tools', [])):
            self.server.increment('parent_task_seen')
        callback='worker_output=' in content and WORKER_RESULT in content
        if callback: self.server.increment('parent_callback')
        if callback:
            block={'type':'text','text':PARENT_RESULT}; stop='end_turn'
        elif (PARENT_TASK in content and self.server.command and not self.server.counts['tool_requests']
              and any(tool.get('name') == 'Bash' for tool in body.get('tools', []))):
            self.server.increment('tool_requests')
            block={'type':'tool_use','id':'tool_fixture','name':'Bash',
                   'input':{'command':self.server.command,'description':'Run the isolated Pebrel delegation fixture','timeout':120000}}
            stop='tool_use'
        else:
            block={'type':'text','text':'PEBREL_CLAUDE_WAITING' if PARENT_TASK in content else 'PEBREL_CLAUDE_OK'}; stop='end_turn'
        message={'id':f'msg_fixture_{request_id}','type':'message','role':'assistant','model':body.get('model','fixture'),
                 'content':[block], 'stop_reason':stop,'stop_sequence':None,'usage':{'input_tokens':1,'output_tokens':1}}
        if not body.get('stream'): self.reply(message); return
        start={**message,'content':[],'stop_reason':None}
        empty={'type':'text','text':''} if block['type']=='text' else {**block,'input':{}}
        delta={'type':'text_delta','text':block['text']} if block['type']=='text' else {'type':'input_json_delta','partial_json':json.dumps(block['input'])}
        self.stream([
            {'type':'message_start','message':start},
            {'type':'content_block_start','index':0,'content_block':empty},
            {'type':'content_block_delta','index':0,'delta':delta},
            {'type':'content_block_stop','index':0},
            {'type':'message_delta','delta':{'stop_reason':stop,'stop_sequence':None},'usage':{'output_tokens':1}},
            {'type':'message_stop'},
        ])
