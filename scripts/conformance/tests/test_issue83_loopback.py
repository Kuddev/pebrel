from pathlib import Path
import http.client
import json
import sys
import threading
import unittest

SCRIPTS = Path(__file__).resolve().parents[2]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))
from conformance.issue83_loopback import FixtureServer, PARENT_TASK, WORKER_TASK, WORKER_RESULT, PARENT_RESULT

class RealCliLoopbackProtocolTests(unittest.TestCase):
    def setUp(self):
        self.server = FixtureServer(command='python delegate.py')
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
    def tearDown(self):
        self.server.shutdown(); self.server.server_close(); self.thread.join()
    def post(self, path, body):
        client = http.client.HTTPConnection(*self.server.server_address, timeout=3)
        client.request('POST', path, json.dumps(body), {'Content-Type':'application/json', 'x-api-key':'fixture-private-placeholder'})
        response=client.getresponse(); raw=response.read().decode(); client.close()
        self.assertEqual(response.status,200)
        return raw
    def test_codex_response_stream_completes_the_actual_worker_marker(self):
        raw=self.post('/v1/responses',{'model':'fixture','input':WORKER_TASK,'stream':True})
        events=[json.loads(line[6:]) for line in raw.splitlines() if line.startswith('data: ')]
        self.assertEqual(events[-1]['type'],'response.completed')
        self.assertEqual(events[-1]['response']['output'][0]['content'][0]['text'],WORKER_RESULT)
        self.assertEqual(self.server.snapshot()['worker_started'],1)
    def test_claude_launches_once_then_accepts_only_the_worker_callback(self):
        def body(text): return {'model':'fixture','tools':[{'name':'Bash'}],'messages':[{'role':'user','content':text}]}
        first=json.loads(self.post('/v1/messages',body(PARENT_TASK)))
        self.assertEqual(first['stop_reason'],'tool_use')
        self.assertEqual(first['content'][0]['input']['command'],'python delegate.py')
        second=json.loads(self.post('/v1/messages',body(PARENT_TASK)))
        self.assertEqual(second['stop_reason'],'end_turn')
        self.assertEqual(self.server.snapshot()['parent_callback'],0)
        final=json.loads(self.post('/v1/messages',body(PARENT_TASK+' worker_output='+WORKER_RESULT)))
        self.assertEqual(final['content'][0]['text'],PARENT_RESULT)
        self.assertEqual(self.server.snapshot()['tool_requests'],1)
        self.assertEqual(self.server.snapshot()['parent_callback'],1)
    def test_claude_stream_uses_native_message_and_tool_json_events(self):
        raw=self.post('/v1/messages',{'tools':[{'name':'Bash'}],'messages':[{'role':'user','content':PARENT_TASK}],'stream':True})
        events=[json.loads(line[6:]) for line in raw.splitlines() if line.startswith('data: ')]
        self.assertEqual(events[0]['type'],'message_start')
        self.assertEqual(json.loads(events[2]['delta']['partial_json'])['command'],'python delegate.py')
        self.assertEqual(events[-1]['type'],'message_stop')
    def test_retained_measurements_contain_only_counts(self):
        self.post('/v1/messages',{'messages':[{'role':'user','content':'synthetic private body'}]})
        counts=self.server.snapshot()
        self.assertTrue(all(isinstance(value,int) for value in counts.values()))
        self.assertNotIn('private',json.dumps(counts))
        self.assertNotIn('api-key',json.dumps(counts))
    def test_standalone_calibration_is_reset_before_product_measurements(self):
        self.server.command = None
        body = {'tools':[{'name':'Bash'}], 'messages':[{'role':'user','content':PARENT_TASK}]}
        first = json.loads(self.post('/v1/messages',body))
        self.assertEqual(first['content'][0]['text'],'PEBREL_CLAUDE_WAITING')
        self.assertEqual(self.server.snapshot()['parent_task_seen'],1)
        self.server.reset()
        self.assertTrue(all(value == 0 for value in self.server.snapshot().values()))
        self.server.command = 'python delegate.py'
        second = json.loads(self.post('/v1/messages',body))
        self.assertEqual(second['stop_reason'],'tool_use')
        self.assertEqual(self.server.snapshot()['tool_requests'],1)

if __name__=='__main__':
    unittest.main()
