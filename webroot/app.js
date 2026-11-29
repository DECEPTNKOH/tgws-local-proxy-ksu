"use strict";
(() => {
  const $ = id => document.getElementById(id);
  const base = "/system/bin/sh /data/adb/modules/tgws_local_proxy/";
  const commands = Object.freeze({
    status: base + "control.sh status",
    start: base + "control.sh start",
    stop: base + "control.sh stop",
    connect: base + "control.sh connect",
    secret: base + "control.sh secret",
    diagnostics: base + "control.sh diagnostics"
  });
  const state = {data:null,busy:false,secretTimer:null};

  function message(value){$("message").textContent=value;$("message").hidden=!value;}
  function exec(name){
    return new Promise((resolve,reject)=>{
      if(!Object.prototype.hasOwnProperty.call(commands,name))return reject(new Error("Недопустимая команда."));
      if(!window.ksu||typeof window.ksu.exec!=="function")return reject(new Error("Откройте интерфейс через приложение KernelSU."));
      const callback="tgws_"+Date.now()+"_"+Math.random().toString(16).slice(2);
      const timer=setTimeout(()=>{delete window[callback];reject(new Error("Нет ответа от KernelSU. Обновите состояние."));},40000);
      window[callback]=(code,out,err)=>{
        clearTimeout(timer);delete window[callback];
        if(Number(code)!==0)reject(new Error(String(err||out||"Команда завершилась с ошибкой.")));
        else resolve(String(out||""));
      };
      try{window.ksu.exec(commands[name],"{}",callback);}
      catch(e){clearTimeout(timer);delete window[callback];reject(e);}
    });
  }
  function hideSecret(){
    clearTimeout(state.secretTimer);state.secretTimer=null;
    $("secret").value="";$("secret").hidden=true;
  }
  function controls(){
    const s=state.data,free=!state.busy&&!!s&&s.operation==="idle";
    const active=!!s&&(s.supervisor==="yes"||s.daemon==="yes");
    const enabled=free&&s.lifecycle==="enabled";
    const canStart=enabled&&!active&&s.key==="valid";
    $("toggle").disabled=!(active?free:canStart);
    $("toggle").textContent=active?"Остановить":"Запустить";
    $("connect").disabled=!(enabled&&s.key==="valid"&&s.result==="ready");
    $("copy").disabled=!(enabled&&s.key==="valid");
    $("refresh").disabled=state.busy;$("diagnostics").disabled=state.busy||!s;
  }
  function render(s){
    state.data=s;
    const ready=s.result==="ready";
    const labels = {
      ready: "Прокси запущен",
      stopped: "Прокси остановлен",
      starting: s.supervisor === "yes" ? "Ожидание запуска" : "Прокси не запущен",
      busy: "Управление временно недоступно",
      process_only: "Запуск не подтверждён",
      port_busy: "Порт 1443 занят",
      invalid_key: "Ошибка ключа",
      disabled: "Модуль выключен",
      removal_pending: "Модуль ожидает удаления",
      update_pending: "Модуль ожидает обновления"
    };
    $("status-label").textContent = labels[s.result] || "Состояние неизвестно";
    const detail = ready ? "Локальный порт 127.0.0.1:1443 открыт." :
      s.listener === "other" ? "Порт 1443 занят." : "";
    $("status-detail").textContent = detail;
    $("status-detail").hidden = !detail;
    $("status-dot").className="dot"+(ready?" ready":s.result==="invalid_key"?" error":"");
    $("diag-supervisor").textContent=s.supervisor==="yes"?"Работает":"Нет";
    $("diag-daemon").textContent=s.daemon==="yes"?"Работает":"Нет";
    $("diag-listener").textContent=({loopback:"127.0.0.1:1443",none:"Не найден",other:"Порт занят",unknown:"Не удалось проверить"})[s.listener]||"—";
    $("diag-lifecycle").textContent=({enabled:"Включён",disabled:"Выключен",removal_pending:"Удаляется",update_pending:"Ожидает перезагрузки"})[s.lifecycle]||"Неизвестно";
    controls();
  }
  async function readStatus(){
    const raw=await exec("status"),s=Object.create(null);
    for(const line of raw.split("\n")){const i=line.indexOf("=");if(i>0)s[line.slice(0,i)]=line.slice(i+1);}
    if(!s.result||!s.lifecycle||!s.key)throw new Error("Некорректный ответ модуля.");
    render(s);return s;
  }
  async function run(task,mutates=false){
    if(state.busy)return;state.busy=true;if(mutates)hideSecret();controls();message("Выполняется…");
    try{await task();}
    catch(e){if(mutates)try{await readStatus();}catch(_){}message(String(e.message||e));}
    finally{state.busy=false;controls();}
  }
  async function clipboard(value,targetId){
    try{if(navigator.clipboard&&navigator.clipboard.writeText){await navigator.clipboard.writeText(value);return true;}}catch(_){}
    const field=$(targetId);field.value=value;field.hidden=false;field.select();
    try{return document.execCommand("copy");}catch(_){return false;}
  }

  $("toggle").onclick=()=>run(async()=>{
    const active=state.data&&(state.data.supervisor==="yes"||state.data.daemon==="yes");
    const start=!active;
    await exec(start?"start":"stop");await readStatus();
    message(start?"Команда запуска завершена.":"Прокси остановлен.");
  },true);
  $("connect").onclick=()=>run(async()=>{await exec("connect");message("Подтвердите подключение в Telegram.");});
  $("copy").onclick=()=>run(async()=>{
    hideSecret();
    const value=(await exec("secret")).trim();
    if(!/^dd[0-9a-fA-F]{32}$/.test(value))throw new Error("Неверный формат ключа.");
    const copied=await clipboard("tg://proxy?server=127.0.0.1&port=1443&secret="+value,"secret");
    if(copied){hideSecret();message("Ссылка скопирована в буфер обмена.");}
    else{
      state.secretTimer=setTimeout(hideSecret,45000);
      message("Не удалось скопировать. Ссылка показана на 45 секунд.");
    }
  });
  $("refresh").onclick=()=>run(async()=>{await readStatus();message("Состояние обновлено.");});
  $("diagnostics").onclick=()=>run(async()=>{
    const report=await exec("diagnostics");
    const copied=await clipboard(report,"report");
    message(copied?"Отчёт скопирован без ключа.":"Отчёт показан ниже.");
  });
  document.addEventListener("visibilitychange",()=>{
    if(document.hidden)hideSecret();
    else if(!state.busy)run(async()=>{await readStatus();message("");});
  });
  window.addEventListener("pagehide",hideSecret);
  controls();run(async()=>{await readStatus();message("");});
})();
