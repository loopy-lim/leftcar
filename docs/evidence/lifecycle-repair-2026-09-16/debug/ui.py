import subprocess,xml.etree.ElementTree as E
adb=['~/Library/Android/sdk/platform-tools/adb','-s','[lan-ip-1]:5555']
s=subprocess.check_output(adb+['shell','cat','/data/local/tmp/leftcar-ui.xml'])
for n in E.fromstring(s).iter('node'):
 if n.get('text') or n.get('content-desc'):print(n.get('text'),n.get('content-desc'),n.get('bounds'))
