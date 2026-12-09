import subprocess,time,pathlib,json
root=pathlib.Path(__file__).resolve().parent.parent
adb=['~/Library/Android/sdk/platform-tools/adb','-s','[lan-ip-1]:5555']
start=time.time();previous=None
for tag in ['LeftcarPointer','LeftcarLanguageKey']:subprocess.run(adb+['shell','setprop','log.tag.'+tag,'DEBUG'],check=True)
with (root/'physical-input-after.log').open('x') as log, (root/'physical-ime-after.jsonl').open('x') as out:
 p=subprocess.Popen(adb+['logcat','-v','epoch','-T','1','-s','LeftcarPointer:I','LeftcarLanguageKey:I','*:S'],stdout=log,stderr=subprocess.STDOUT)
 try:
  while time.time()-start<300:
   value=subprocess.check_output(adb+['shell','settings','get','secure','selected_input_method_subtype'],text=True).strip()
   if value!=previous:
    out.write(json.dumps({'hostTime':time.time(),'selectedSubtype':value})+'\n');out.flush();print(value,flush=True);previous=value
   time.sleep(.2)
 finally:
  p.terminate();p.wait(timeout=5)
  for tag in ['LeftcarPointer','LeftcarLanguageKey']:subprocess.run(adb+['shell','setprop','log.tag.'+tag,'INFO'])
print('physical input capture complete',flush=True)
