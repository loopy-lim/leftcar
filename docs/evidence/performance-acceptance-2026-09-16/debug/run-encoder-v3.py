import importlib.util,subprocess,time,pathlib,json
r=pathlib.Path(__file__).resolve().parent.parent
s=importlib.util.spec_from_file_location('stats','tools/stream-stats.py');m=importlib.util.module_from_spec(s);s.loader.exec_module(m);token=m.load_token('TB710FU')
def active():return any(x.get('state') in ['running','starting'] for x in m.get_status('127.0.0.1',7777,token).get('sessions',[]))
for mode,content,limit,geometry in [('single','moving',5,'1440p'),('singleAve','moving',5,'1440p'),('dualAve','moving',5,'4k-tile'),('dual','moving',5,'4k-tile')]:
 if active():print('Stopped: device stream active',flush=True);break
 name=f'encoder-v3-{mode}-{limit}-{content}-{geometry}'
 with (r/(name+'.json')).open('x') as out, (r/(name+'.stderr.log')).open('x') as err:
  p=subprocess.Popen(['/tmp/leftcar-acceptance-tile-probe-v3',mode,'15',content,str(limit),geometry],stdout=out,stderr=err)
  valid=True
  while p.poll() is None:
   time.sleep(1)
   if active():p.terminate();p.wait();valid=False;break
 (r/(name+'-receipt.json')).write_text(json.dumps({'valid':valid and p.returncode==0,'returncode':p.returncode,'boundary':'host-only synthetic encode, excludes capture/network/decoder/physical display'})+'\n')
 print(name,p.returncode,valid,flush=True)
 if not valid:break
