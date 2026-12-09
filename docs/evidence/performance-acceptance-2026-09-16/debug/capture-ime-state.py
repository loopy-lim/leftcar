import subprocess,time,pathlib,json,selectors
root=pathlib.Path(__file__).resolve().parent.parent
adb=['~/Library/Android/sdk/platform-tools/adb','-s','[lan-ip-1]:5555']
start=time.time(); previous=None
with (root/'physical-ime-state.jsonl').open('x') as out:
 while time.time()-start<90:
  value=subprocess.check_output(adb+['shell','settings','get','secure','selected_input_method_subtype'],text=True).strip()
  if value!=previous:
   out.write(json.dumps({'hostTime':time.time(),'selectedSubtype':value})+'\n');out.flush();print(value,flush=True);previous=value
  time.sleep(.2)
print('IME state capture complete',flush=True)
