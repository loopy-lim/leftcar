import sys,pathlib,subprocess,json,time,hashlib,threading,re
root=pathlib.Path(__file__).resolve().parent.parent
name=sys.argv[1];duration=sys.argv[2] if len(sys.argv)>2 else '182'
adb=['~/Library/Android/sdk/platform-tools/adb','-s','[lan-ip-1]:5555']
def boundary():
 a=time.time();device=float(subprocess.check_output(adb+['shell','date','+%s.%N'],text=True));b=time.time()
 return {'hostBefore':a,'hostAfter':b,'deviceTime':device}
pid=subprocess.check_output(adb+['shell','pidof','leftcar.ll3.kr'],text=True).strip()
assert pid.isdigit()
installed_path=subprocess.check_output(adb+['shell','pm','path','leftcar.ll3.kr'],text=True).strip().removeprefix('package:')
installed_hash=hashlib.sha256(subprocess.check_output(adb+['exec-out','cat',installed_path])).hexdigest()
b={'start':boundary(),'apkSha256':installed_hash,'devicePid':int(pid),
   'workloadBrowser':sys.argv[3] if len(sys.argv)>3 else 'UNSPECIFIED_REQUIRES_BINDING_RECEIPT'}
assert not (root/(name+'.jsonl')).exists()
b['hostBinarySha256']=hashlib.sha256(pathlib.Path('/Applications/Leftcar Host.app/Contents/MacOS/leftcar-host-desktop').read_bytes()).hexdigest()
b['hostShimSha256']=hashlib.sha256(pathlib.Path('/Applications/Leftcar Host.app/Contents/Resources/libleftcar_capture.dylib').read_bytes()).hexdigest()
stop_monitor=threading.Event()
def monitor():
 with (root/(name+'-foreground.jsonl')).open('x') as out:
  while not stop_monitor.is_set():
   try:
    state=subprocess.check_output(adb+['shell','dumpsys','activity','activities'],text=True,timeout=4)
    active=[line.strip() for line in state.splitlines() if 'topResumedActivity=' in line]
    out.write(json.dumps({'hostTime':time.time(),'topResumed':active})+'\n');out.flush()
   except (subprocess.SubprocessError,OSError) as error:out.write(json.dumps({'hostTime':time.time(),'error':type(error).__name__})+'\n');out.flush()
   stop_monitor.wait(3)
monitor_thread=threading.Thread(target=monitor,daemon=True);monitor_thread.start()
with (root/(name+'-native.log')).open('w') as native:
 log=subprocess.Popen(adb+['logcat','-v','epoch','--pid='+pid,'-T','1','-s','LeftcarNative:I','*:S'],stdout=native,stderr=subprocess.STDOUT)
 try:
  with (root/(name+'-stats.log')).open('w') as out:
   result=subprocess.run([sys.executable,'tools/stream-stats.py','--device','TB710FU','--duration',duration,'--log',str(root/(name+'.jsonl'))],stdout=out,stderr=subprocess.STDOUT)
 finally:
  log.terminate();log.wait(timeout=5);stop_monitor.set();monitor_thread.join(timeout=5)
 b['end']=boundary();b['collectorReturncode']=result.returncode
(root/(name+'-boundaries.json')).write_text(json.dumps(b,indent=2)+'\n')
source=pathlib.Path('artifacts/input-performance-2026-09-16/motion-source-cadence.jsonl')
with (root/(name+'-source.jsonl')).open('w') as output:
 for line in source.read_text().splitlines():
  row=json.loads(line)
  if b['start']['hostBefore']<=row['serverTime']<=b['end']['hostAfter']:output.write(line+'\n')
print(json.dumps({'name':name,'duration':float(duration),'completed':True}),flush=True)
