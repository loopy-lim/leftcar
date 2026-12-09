import pathlib,subprocess,json,importlib.util,time,hashlib
r=pathlib.Path(__file__).resolve().parent.parent
spec=importlib.util.spec_from_file_location('stats','tools/stream-stats.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);token=m.load_token('TB710FU')
def active():return any(s.get('state') in ['running','starting'] for s in m.get_status('127.0.0.1',7777,token).get('sessions',[]))
if active():raise SystemExit('Host has an active stream: isolated pacing probe not started')
for trial,order in enumerate([['recorded','burst16','custom16'],['custom16','recorded','burst16'],['burst16','custom16','recorded']],1):
 for mode in order:
  name=f'pacing-replay-v2-{mode}-{trial}'
  with (r/(name+'.json')).open('x') as out,(r/(name+'.stderr.log')).open('x') as err:
   p=subprocess.Popen(['/private/tmp/leftcar-pacing-replay-v2',str(r/'pacing-replay-fixture.json'),mode,'1'],stdout=out,stderr=err)
   conflict=False
   while p.poll() is None:
    time.sleep(1)
    if active():p.terminate();p.wait();conflict=True;break
  if p.returncode or conflict:raise SystemExit(f'Probe invalid: {name} rc={p.returncode} streamConflict={conflict}')
  v=json.loads((r/(name+'.json')).read_text());assert v['sourceSamples']==181 and v['observations']==181 and v['qosClass']==33
  print(json.dumps({'trial':trial,'mode':mode,'qosClass':v['qosClass'],'drain':v['pacingDrainUs'],'tail':v['pacingIncludingTailUs'],'overBudget':v['drainOverFrameBudget']}),flush=True)
(r/'pacing-replay-v2-receipt.json').write_text(json.dumps({'valid':True,'trials':3,'modes':['recorded','burst16','custom16'],'sampleCountPerTrial':181,'deviceAccess':False,'streamConflict':False,'qosClass':33,'probeSha256':hashlib.sha256(pathlib.Path('/private/tmp/leftcar-pacing-replay-v2').read_bytes()).hexdigest(),'boundary':'actual production network queue priority, packet preparation and sleep pacing only; no network send or video rendering'},indent=2)+'\n')
