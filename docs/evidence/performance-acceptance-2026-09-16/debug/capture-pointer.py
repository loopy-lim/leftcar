import subprocess,time,pathlib,json,selectors
r=pathlib.Path(__file__).resolve().parent.parent
adb=['~/Library/Android/sdk/platform-tools/adb','-s','[lan-ip-1]:5555'];start=time.time()
subprocess.run(adb+['shell','setprop','log.tag.LeftcarPointer','DEBUG'],check=True)
with (r/'physical-pointer-before.log').open('w') as out, (r/'physical-touchpad-kernel.jsonl').open('w') as raw:
 p=subprocess.Popen(adb+['logcat','-v','epoch','-T','1','-s','LeftcarPointer:I','*:S'],stdout=out,stderr=subprocess.STDOUT)
 g=subprocess.Popen(adb+['shell','getevent','-lt','/dev/input/event12'],stdout=subprocess.PIPE,text=True)
 sel=selectors.DefaultSelector();sel.register(g.stdout,selectors.EVENT_READ)
 try:
  while time.time()-start<90:
   for key,_ in sel.select(timeout=.5):
    line=key.fileobj.readline().strip()
    tokens=line.split()
    if len(tokens)<3:continue
    kind,code,value=tokens[-3:]
    record={'hostTime':time.time(),'type':kind,'code':code}
    if code not in ['ABS_X','ABS_Y','ABS_MT_POSITION_X','ABS_MT_POSITION_Y']:record['value']=value
    raw.write(json.dumps(record)+'\n');raw.flush()
 finally:
  p.terminate();g.terminate();p.wait(timeout=5);g.wait(timeout=5)
  subprocess.run(adb+['shell','setprop','log.tag.LeftcarPointer','INFO'])
(r/'physical-pointer-window.json').write_text(json.dumps({'hostStart':start,'hostEnd':time.time(),'devicePath':'/dev/input/event12','xyValuesRecorded':False},indent=2)+'\n')
print('physical input capture complete')
