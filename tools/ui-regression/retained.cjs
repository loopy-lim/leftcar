const {chromium}=require('playwright-core');const assert=require('node:assert/strict');
(async()=>{const browser=await chromium.launch({headless:true});let failures=0;
const test=async(name,fn)=>{const page=await browser.newPage();try{page.setDefaultTimeout(3000);await fn(page);console.log(`PASS ${name}`);}catch(e){failures++;console.error(`FAIL ${name}: ${e.stack}`);}finally{await page.close();}};
const open=(page,file)=>page.goto(`file://${process.env.UI_TEST_DIR||'/tmp/leftcar-task4-ui'}/${file}`);
try{
await test('actual pairing camera settings failure retry and foreground permission refresh',async page=>{
 await open(page,'camera.html');await page.waitForFunction(()=>window.cameraIo?.setPermission);
 await page.evaluate(()=>window.cameraIo.setPermission({granted:false,canAskAgain:false}));
 const settings=page.getByRole('button',{name:/설정|Settings/});await settings.click();await page.evaluate(()=>window.cameraIo.settings.shift().reject(new Error('설정을 열지 못했습니다')));
 await page.getByText(/설정을 열지 못했습니다/).waitFor({timeout:2000});
 await settings.click();await page.evaluate(()=>window.cameraIo.settings.shift().resolve());
 await page.evaluate(()=>window.cameraIo.listeners.forEach(listener=>listener('active')));await page.waitForFunction(()=>window.cameraIo.requests.length===1);
 await page.evaluate(()=>window.cameraIo.requests.shift().reject(new Error('권한을 확인하지 못했습니다')));
 await page.getByText(/권한을 확인하지 못했습니다/).waitFor({timeout:2000});
 await page.getByRole('button',{name:/다시|Retry/}).click();await page.waitForFunction(()=>window.cameraIo.requests.length===1);
 await page.evaluate(()=>window.cameraIo.requests.shift().resolve({granted:true,canAskAgain:true}));await page.getByTestId('live-camera').waitFor();
 await page.evaluate(()=>window.mountCamera(false));await page.waitForFunction(()=>window.cameraIo.listeners.size===0);
});
}finally{await browser.close();}if(failures)process.exitCode=1;})().catch(e=>{console.error(e);process.exitCode=1;});
