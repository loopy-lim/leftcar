import importlib.util,json,socket,sys,pathlib,time
spec=importlib.util.spec_from_file_location('stats','tools/stream-stats.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
token=m.load_token('TB710FU');command=sys.argv[1];args=json.loads(sys.argv[2])
with socket.create_connection(('127.0.0.1',7777),timeout=30) as s:
 s.sendall((json.dumps({'command':command,'args':args,'token':token})+'\n').encode());r=json.loads(s.makefile().readline())
if len(sys.argv)>3:pathlib.Path(sys.argv[3]).write_text(json.dumps({'time':time.time(),'command':command,'args':args,'response':r},indent=2))
print(json.dumps(r));sys.exit(0 if r.get('ok') else 1)
