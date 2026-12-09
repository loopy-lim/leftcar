import json,math,re,sys,subprocess
from pathlib import Path
root=Path(__file__).resolve().parent.parent
name=sys.argv[1]
rows=[json.loads(l) for l in (root/(name+'.jsonl')).read_text().splitlines()]
b=json.loads((root/(name+'-boundaries.json')).read_text())
assert rows and all(len(r['sessions'])==1 for r in rows)
s=[r['sessions'][0] for r in rows];lo,hi=rows[0]['time'],rows[-1]['time']
elapsed=rows[-1]['monotonicTime']-rows[0]['monotonicTime']
def dist(values):
 a=sorted(v for v in values if isinstance(v,(int,float)) and not isinstance(v,bool) and math.isfinite(v))
 return {'samples':len(a),**{k:a[max(0,math.ceil(len(a)*q)-1)] for k,q in [('min',0),('p5',.05),('p50',.5),('p95',.95),('max',1)]}} if a else {'samples':0}
def device_time(host):
 endpoints=[(b[k]['hostBefore']+b[k]['hostAfter'])/2 for k in ['start','end']]
 fraction=(host-endpoints[0])/(endpoints[1]-endpoints[0])
 return b['start']['deviceTime']+fraction*(b['end']['deviceTime']-b['start']['deviceTime'])
perf=[];network=[]
for line in (root/(name+'-native.log')).read_text().splitlines():
 try:t=float(line.split()[0])
 except (ValueError,IndexError):continue
 if not device_time(lo)<=t<=device_time(hi):continue
 if 'LeftcarViewerPerf' in line:
  fields=dict(re.findall(r'(\w+)=(Some\([^)]+\)|\S+)',line));fields['time']=t;perf.append(fields)
 if 'split Left latency' in line:
  match=re.search(r'networkRttMs=Some\((\d+)\)',line)
  if match:network.append(int(match[1]))
source=[json.loads(l) for l in (root/(name+'-source.jsonl')).read_text().splitlines() if lo<=json.loads(l)['serverTime']<=hi]
binding_path=root/'performance-source-binding.json'
if binding_path.exists():
 binding=json.loads(binding_path.read_text())
 all_source=source
 source=[v for v in all_source if abs(v['serverTime']-v['clientTime']/1000-binding['navigationTimeOriginSeconds'])<=binding['toleranceSeconds']]
 (root/(name+'-source-binding-filter.json')).write_text(json.dumps({'binding':binding,'totalSamples':len(all_source),'boundDocumentSamples':len(source),'otherDocumentSamples':len(all_source)-len(source)},indent=2)+'\n')
source_report={'samples':len(source)}
if len(source)>1:
 source_report.update(allVisible=all(v['visibility']=='visible' for v in source),allFocused=all(v['focused'] for v in source),allRunning=all(v['running'] for v in source),allFullscreen=all(v['fullscreen'] for v in source),canvasSizes=sorted({(v['width'],v['height']) for v in source}),errors=sorted({v['error'] for v in source if v['error']}),frameFailureDelta=source[-1]['frameFailures']-source[0]['frameFailures'],rafFps=1000*(source[-1]['frames']-source[0]['frames'])/(source[-1]['clientTime']-source[0]['clientTime']),maxGapSeconds=max(y['serverTime']-x['serverTime'] for x,y in zip(source,source[1:])),coveredSeconds=source[-1]['serverTime']-source[0]['serverTime'])
if not network: network=[v['receiverRttMs'] for v in s if isinstance(v.get('receiverRttMs'),(int,float))]
ages=[int(m[1]) for v in perf if (m:=re.fullmatch(r'Some\((\d+)\)',v.get('releaseCaptureAgeMs','')))]
identities={(v.get('process'),v.get('stream'),v.get('incarnation'),v.get('kind'),v.get('outputStage')) for v in perf}
continuous=len(perf)>1 and len(identities)==1 and all(0<y['time']-x['time']<=2.5 and int(y['released'])>=int(x['released']) for x,y in zip(perf,perf[1:]))
release_fps=(int(perf[-1]['released'])-int(perf[0]['released']))/(perf[-1]['time']-perf[0]['time']) if continuous else None
subprocess.run([sys.executable,'tools/stream-gate.py','--log',str(root/(name+'.jsonl')),'--min-duration','180','--report',str(root/(name+'-gate.json'))],stdout=subprocess.DEVNULL)
status=json.loads((root/(name+'-gate.json')).read_text())
gates=[]
def gate(name,verdict,detail):gates.append({'name':name,'verdict':verdict,'detail':detail})
gate('host-and-receiver-status',status['verdict'],status['scope'])
foreground_path=root/(name+'-foreground.jsonl')
if foreground_path.exists():
 foreground=[json.loads(line) for line in foreground_path.read_text().splitlines()]
 valid=[row for row in foreground if lo-4<=row['hostTime']<=hi+4]
 clean=bool(valid) and all('error' not in row and row.get('topResumed') and all('leftcar.ll3.kr/dev.leftcar.viewer.stream.StreamActivity ' in activity for activity in row['topResumed']) for row in valid)
 covered=bool(valid) and valid[-1]['hostTime']-valid[0]['hostTime']>=elapsed-6
 gate('tablet-foreground','PASS' if clean and covered else 'FAIL',{'samples':len(valid),'allStreamActivity':clean,'fullCoverage':covered})

source_valid=len(source)>1 and all(source_report[k] for k in ['allVisible','allFocused','allRunning','allFullscreen']) and not source_report['errors'] and source_report['frameFailureDelta']==0 and source_report['rafFps']>=57 and source_report['maxGapSeconds']<=2.5 and source_report['coveredSeconds']>=elapsed-3
source_valid=source_valid and len({v['workload'] for v in source})==1 and source[0]['workload']=='seeded-full-frame-texture-pan-rotation-and-shapes-v1'
gate('high-motion-source','PASS' if source_valid else 'FAIL',source_report)
coverage=continuous and perf[-1]['time']-perf[0]['time']>=elapsed-3
gate('output-continuity','PASS' if coverage else 'UNKNOWN',{'identities':[list(v) for v in identities],'samples':len(perf),'releaseFps':release_fps})
age_stats=dist(ages);rtt_stats=dist(network)
known_age=coverage and len(ages)>=len(perf)*.9 and all(v.get('outputStage') in ['surface-release','scheduled-paired-surface-release'] for v in perf)
gate('capture-to-software-release','UNKNOWN' if not known_age else 'PASS' if age_stats['p95']<=50 else 'FAIL',age_stats)
gate('network-rtt','UNKNOWN' if len(network)<elapsed*.8 else 'PASS' if rtt_stats['p95']<=20 else 'FAIL',rtt_stats)
fields=['kbps','captureFps','encodeOutputFps','renderedFps','joinedRenderedFps','receiverSplitCaptureAgeMs','receiverSplitWireMs','pairReadyDeltaP95Us','encodedPairCallbackP95Us','sendBlockP95Us','sendPaceP95Us','encodedQueueOldestUs','captureQueueOldestUs','currentBitrate','splitEncodedQueueOldestUs','splitCaptureQueueOldestUs']
report={'apkSha256':b['apkSha256'],'durationSeconds':elapsed,'configuration':status['configuration'],'source':source_report,'captureCounterFps':(s[-1]['captureCallbacks']-s[0]['captureCallbacks'])/elapsed,'softwareReleaseCounterFps':release_fps,'snapshotMetrics':{f:dist(v.get(f) for v in s) for f in fields},'releaseCaptureAgeSnapshotsMs':age_stats,'networkRttSnapshotsMs':rtt_stats,'counterDeltas':status['counterDeltas'],'gates':gates,'softwareVideoVerdict':'FAIL' if any(g['verdict']=='FAIL' for g in gates) else 'UNKNOWN' if any(g['verdict']=='UNKNOWN' for g in gates) else 'PASS','physicalInputVerdict':'UNVERIFIED','boundary':'Software output is scheduled paired Surface release for split; not optical panel timing. Percentiles are periodic snapshot samples. No physical input or Parsec A/B acceptance.'}
(root/(name+'-metrics.json')).write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
