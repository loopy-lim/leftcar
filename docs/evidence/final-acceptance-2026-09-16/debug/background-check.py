import importlib.util,json,time,pathlib,subprocess
r=pathlib.Path(__file__).resolve().parent.parent
s=importlib.util.spec_from_file_location('stats','tools/stream-stats.py');m=importlib.util.module_from_spec(s);s.loader.exec_module(m);token=m.load_token('TB710FU')
adb=['~/Library/Android/sdk/platform-tools/adb','-s','[lan-ip-1]:5555']
end=time.monotonic()+80
with (r/'background-current.jsonl').open('x') as f:
 while time.monotonic()<end:
  row={'time':time.time(),'status':m.get_status('127.0.0.1',7777,token)}
  a=subprocess.check_output(adb+['shell','dumpsys','activity','activities'],text=True)
  v=subprocess.check_output(adb+['shell','dumpsys','activity','services','leftcar.ll3.kr'],text=True)
  row['top']=[l.strip() for l in a.splitlines() if 'topResumedActivity=' in l]
  row['service']=[l.strip() for l in v.splitlines() if 'StreamConnectionService' in l or 'isForeground=' in l]
  f.write(json.dumps(row)+'\n');f.flush();time.sleep(3)
print('background observation complete')
