const TABS = {
  Staff: ['staff_id','name','line_user_id','role','default_shift'],
  Leave_Schedule: ['date','staff_id','time_slot','type'],
  Tasks_Supplies: ['task_id','item','status','reporter_id','buyer_id','eta','photo_file_id','created_at','updated_at','notify_error'],
  Fridge_Items: ['item_id','staff_id','zone','photo_url','stored_date','expire_date','status','notified_at'],
  Snack_Calendar: ['date','time_slot','snack_name','expected_headcount','buyer','status'],
  Guides: ['guide_id','category','title','content','image_url','updated_at']
};
const ITEMS = ['餐巾紙','擦手紙','酒精'];

function setup() {
  const ss = SpreadsheetApp.openById(prop_('SHEET_ID'));
  Object.keys(TABS).forEach(name => {
    const sheet = ss.getSheetByName(name) || ss.insertSheet(name);
    if (sheet.getLastRow() === 0) sheet.appendRow(TABS[name]);
    sheet.setFrozenRows(1);
  });
}

function doPost(e) {
  if (!e || !e.parameter || e.parameter.key !== prop_('WEBHOOK_SECRET')) return ContentService.createTextOutput('unauthorized');
  const payload = JSON.parse(e.postData.contents);
  (payload.events || []).forEach(event => {
    try { processEvent_(event); } catch (err) { console.error(err); }
  });
  return ContentService.createTextOutput('ok');
}

function processEvent_(event) {
  const id = event.webhookEventId || event.message && event.message.id || event.replyToken;
  const cache = CacheService.getScriptCache();
  if (id && cache.get('event:' + id)) return;
  const user = event.source && event.source.userId;
  if (!user) return;
  if (event.type === 'postback') handlePostback_(event, user);
  else if (event.type === 'message' && event.message.type === 'text') handleText_(event, user);
  else if (event.type === 'message' && event.message.type === 'image') handleImage_(event, user);
  if (id) cache.put('event:' + id, '1', 21600);
}

function handleText_(event, user) {
  const text = event.message.text.trim();
  const match = /^缺貨\s*(餐巾紙|擦手紙|酒精)$/.exec(text);
  if (!match) return reply_(event.replyToken, '請輸入「缺貨 餐巾紙」、「缺貨 擦手紙」或「缺貨 酒精」。');
  const pending = findOpen_(match[1]);
  if (pending) return reply_(event.replyToken, match[1] + '已有通報，狀態：' + pending.status + '。');
  CacheService.getScriptCache().put('pending:' + user, match[1], 600);
  reply_(event.replyToken, '請在 10 分鐘內傳送' + match[1] + '剩餘量照片。');
}

function handleImage_(event, user) {
  const cache = CacheService.getScriptCache();
  const item = cache.get('pending:' + user);
  if (!item) return reply_(event.replyToken, '請先輸入「缺貨 餐巾紙」等品項，再傳照片。');
  const lock = LockService.getScriptLock();
  lock.waitLock(10000);
  try {
    const existing = findOpen_(item);
    if (existing) return reply_(event.replyToken, item + '已有通報，狀態：' + existing.status + '。');
    const response = UrlFetchApp.fetch('https://api-data.line.me/v2/bot/message/' + encodeURIComponent(event.message.id) + '/content', {headers:{Authorization:'Bearer ' + prop_('LINE_CHANNEL_ACCESS_TOKEN')}});
    const file = DriveApp.getFolderById(prop_('DRIVE_FOLDER_ID')).createFile(response.getBlob().setName(item + '-' + event.message.id + '.jpg'));
    const taskId = Utilities.getUuid();
    const buyer = prop_('BUYER_LINE_USER_ID');
    const sheet = sheet_('Tasks_Supplies');
    sheet.appendRow([taskId,item,'待處理',user,buyer,'',file.getId(),new Date(),new Date(),'']);
    cache.remove('pending:' + user);
    const notified = push_(buyer, {type:'template',altText:item + '缺貨通報',template:{type:'buttons',text:item + '缺貨，請安排採買。',actions:[{type:'postback',label:'已叫貨',data:'action=ordered&task=' + taskId}]}});
    if (!notified) sheet.getRange(sheet.getLastRow(), 10).setValue('buyer:' + new Date().toISOString());
    reply_(event.replyToken, notified ? item + '已通報，採買人員已收到通知。' : item + '已通報，但通知採買人員失敗，已記錄並請行政窗口處理。');
  } finally { lock.releaseLock(); }
}

function handlePostback_(event, user) {
  const p = Object.fromEntries(event.postback.data.split('&').map(x => x.split('=')));
  const lock = LockService.getScriptLock(); lock.waitLock(10000);
  try {
    const sheet = sheet_('Tasks_Supplies');
    const rows = sheet.getDataRange().getValues();
    const i = rows.findIndex((r,n) => n > 0 && r[0] === p.task);
    if (i < 0) return reply_(event.replyToken, '找不到通報。');
    const row = rows[i];
    if (user !== row[4]) return reply_(event.replyToken, '只有指定採買人員能更新狀態。');
    const next = p.action === 'ordered' && row[2] === '待處理' ? '已叫貨' : p.action === 'arrived' && row[2] === '已叫貨' ? '已到貨' : null;
    if (!next) return reply_(event.replyToken, '此通報已更新，或目前不能執行這個操作。');
    sheet.getRange(i + 1, 3).setValue(next);
    sheet.getRange(i + 1, 9).setValue(new Date());
    const messages = [{type:'text',text:row[1] + '狀態已更新為「' + next + '」。'}];
    if (next === '已叫貨') messages.push({type:'template',altText:row[1] + '採買進度',template:{type:'buttons',text:row[1] + '已叫貨。到貨後請確認。',actions:[{type:'postback',label:'已到貨',data:'action=arrived&task=' + p.task}]}});
    line_('/v2/bot/message/reply', {replyToken:event.replyToken,messages:messages});
    if (!push_(row[3], {type:'text',text:row[1] + '採買進度：' + next})) sheet.getRange(i + 1, 10).setValue('reporter:' + next + ':' + new Date().toISOString());
  } finally { lock.releaseLock(); }
}

function findOpen_(item) {
  const rows = sheet_('Tasks_Supplies').getDataRange().getValues();
  const row = rows.slice(1).find(r => r[1] === item && (r[2] === '待處理' || r[2] === '已叫貨'));
  return row ? {status:row[2]} : null;
}
function sheet_(name) { return SpreadsheetApp.openById(prop_('SHEET_ID')).getSheetByName(name); }
function prop_(name) { const value = PropertiesService.getScriptProperties().getProperty(name); if (!value) throw new Error('Missing property: ' + name); return value; }
function reply_(token, text) { line_('/v2/bot/message/reply', {replyToken:token,messages:[{type:'text',text:text}]}); }
function push_(to, message) { return line_('/v2/bot/message/push', {to:to,messages:[message]}); }
function line_(path, body) {
  const res = UrlFetchApp.fetch('https://api.line.me' + path, {method:'post',contentType:'application/json',muteHttpExceptions:true,headers:{Authorization:'Bearer ' + prop_('LINE_CHANNEL_ACCESS_TOKEN')},payload:JSON.stringify(body)});
  const ok = res.getResponseCode() === 200;
  if (!ok) console.error('LINE ' + path + ' ' + res.getResponseCode() + ' ' + res.getContentText());
  return ok;
}
