// Run next to playwright-core in a disposable Windows directory.
// Use --instalado for the installed server and --json=... for a synthetic QA export.
import {chromium} from "playwright-core";
import {strict as assert} from "node:assert";
import {readFile} from "node:fs/promises";

const installed = process.argv.includes("--instalado");
const origin = "http://127.0.0.1:" + (installed ? "47683" : "47684");
const json = process.argv.find(s => s.startsWith("--json="))?.slice(7);
const screenshots = process.argv.includes("--capturas");
const browser = await chromium.launch({channel: "msedge", headless: true,
  args: ["--no-first-run", "--disable-background-networking", "--disable-sync"]});
try {
  const page = await browser.newPage({viewport: {width: 1390, height: 900}});
  page.setDefaultTimeout(6000);
  const problems = [];
  let requests = 0;
  page.on("pageerror", error => problems.push(error.message));
  page.on("console", entry => { if (entry.type() === "error") problems.push(entry.text()); });
  page.on("request", req => {
    if (new URL(req.url()).origin !== origin) problems.push("External request");
    requests++;
  });
  const $ = selector => page.locator(selector);
  const size = async width => {
    await page.setViewportSize({width, height: 900});
    await page.evaluate(() => document.fonts.ready);
    const actual = await page.evaluate(() => document.documentElement.scrollWidth);
    assert.equal(actual, width, "Horizontal overflow on " + page.url() + " at " + width);
  };
  const snapshot = async name => {
    if (screenshots) await page.screenshot({path: "guia-" + name + ".png", animations: "disabled"});
  };
  const routes = ["/", "/p2p", "/protocol", "/testes", "/medicoes", "/pacotes", "/metricas"];
  const anchors = new Map(), links = new Set();
  const actions = ["instalador", "executavel", "portatil", "repositorio", "bundle", "fonte",
                   "protocolo", "relay", "somas"];
  const submitted = [];
  // Intercept every package action so CI never opens the real user folder.
  await page.route(origin + "/mostrar-*", async route => {
    const request = route.request();
    submitted.push([request.method(), (await request.allHeaders()).origin, request.url()]);
    await route.fulfill({status: 204});
  });
  for (const path of routes) {
    const response = await page.goto(origin + path);
    assert.equal(response.status(), 200);
    const version = response.headers()["x-manga-version"];
    assert.equal(version, "2.4.0");
    assert.ok((await page.title()).endsWith("Manga " + version));
    assert.equal(await $("main h1:visible").count(), 1);
    // Also load the below-the-fold screenshot even on short viewports.
    await $("img").evaluateAll(list => Promise.all(list.map(img => {
      img.loading = "eager";
      return img.decode();
    })));
    assert.ok(await $("img").evaluateAll(list => list.every(img => img.complete && img.naturalWidth > 0)), path);
    const brand = $(".brand img");
    assert.equal(await brand.getAttribute("src"), "/icone.png");
    assert.ok(await brand.evaluate(img => img.naturalWidth === img.naturalHeight &&
      img.width === img.height && parseFloat(getComputedStyle(img).borderRadius) > 0), path);
    if (path === "/p2p") {
      const help = await $("main").innerText();
      assert.match(help, /barra superior/);
      for (const term of ["P2P2-", "P2PR2-", "Meus envios", "Somente relay", "Identidade alterada", "Reduzir movimento", "Recuperação de acesso"]) assert.ok(help.includes(term), term);
      assert.match(help, /Desconectar servidor/);
      assert.match(help, /Esquecer neste PC/);
      assert.match(help, /Início → Atualizações/);
      assert.match(help, /atualizações automáticas vêm ativadas por padrão/i);
      assert.doesNotMatch(help, /Ativar atualizações|Verificar manualmente/);
      assert.match(help, /Verificar e baixar/);
      assert.match(help, /Reiniciar e atualizar/);
      for (const term of ["Sair do Manga", "Alt + F4", "Testar conexão", "Cloudflare", "4 MiB", "Uso de internet", "Som do app", "Som do PC", "Ver prévias", "Economizar dados", "Efeitos de animação"]) {
        assert.ok(help.includes(term), term);
      }
      assert.match(help, /encerra a chamada e a transmissão automaticamente/);
      assert.doesNotMatch(help, /para instalar imediatamente, encerre a chamada/i);
      assert.match(help, /Ctrl \+ F/);
      assert.match(help, /salva as alterações automaticamente/);
      assert.match(help, /Usar padrão do Manga/);
      assert.match(help, /Configurações → Microfone/);
      assert.doesNotMatch(help, /Configurações → Áudio|clique em Salvar/i);
      assert.match(help, /Isolamento de ruídos/);
      for (const title of ["botão direito", "engrenagem ao lado do fone", "Perfil de voz",
          "Voz focada", "Entrada direta", "Personalizado", "Cancelamento de eco",
          "Ganho automático", "Apertar para falar", "F6", "Volume de entrada", "Nível de entrada",
          "Volume de saída", "0% a 200%", "Configurações de voz", "Armazenamento e dados", "Mover agora", "Assistir", "Parar de assistir",
          "fundo do canal", "Do computador", "Slides", "Escurecer",
          "Soundboard", "Volume dos efeitos", "Este som", "Prévia privada", "Pausar", "Silenciar efeitos sonoros", "Aplicar a todos",
          "Baixar sons ao conectar", "Compartilhar sons em cache", "Só quem enviou pode excluir", "Aplicar recorte", "Ajustar foto", "Adicionar foto", "Trocar foto", "Compartilhar foto", "Baixar fotos de perfil", "Compartilhar fotos em cache", "Microfone ligado", "Microfone silenciado", "Entrada em 0%", "Reduzir vento", "Limpar cache", "256 MiB", "30 dias", "Por servidor", "Ausente", "Offline",
          "Enquanto assisto", "Upload total do PC", "Métricas e conexão", "Membros", "Ctrl + K", "rascunho", "abas Canais e Membros", "Sem limite", "Seguir o PC", "Usar 50%", "Cota por sessão", "Sons e avisos", "Volume dos avisos", "Mensagem recebida", "Apagar histórico local", "Guardar rascunhos desta conversa", "Ctrl + Shift + I", "Ativar som deste canal", "10 MiB", "Nova publicação", "Arquivos privados", "4.096 arquivos", "Stop · Parar envio", "vira seed automaticamente", "@silent"]) {
        assert.ok(help.includes(title), title);
      }
      assert.match(help, /cartões ficam centralizados abaixo do vídeo/i);
      assert.match(help, /Painel P2P é exclusivo do proprietário/);
      assert.match(help, /Configurações → Rede e contribuição/);
      assert.doesNotMatch(help, /Painel P2P → (Contribuição|Métricas)|Aplicar limites/);
      assert.match(help, /Ouvir.*durante a reprodução/);
      assert.match(help, /memória do PC e não é enviada à sala/);
      assert.doesNotMatch(help, /Servidores P2P →|nova janela|janela principal/i);
      assert.deepEqual(await $(".book img").evaluateAll(images => images.map(i => i.getAttribute("src"))),
        ["/janela.png", "/criar.png", "/microfone-ligado.png", "/fundo-canal.png", "/adicionar-som.png", "/soundboard.png", "/conversa.png", "/configuracoes.png", "/recorte-perfil.png", "/sons.png", "/microfone.png", "/fone.png", "/voz.png", "/atalhos.png", "/vento.png", "/rede.png", "/rotas.png", "/participantes.png", "/telas.png", "/qualidade.png", "/contribuicao.png", "/cache.png"]);
    }
    if (path === "/medicoes") assert.equal(await $(".book img").count(), 1);
    const ids = await page.locator("[id]").evaluateAll(items => items.map(n => n.id));
    assert.equal(new Set(ids).size, ids.length);
    anchors.set(path, ids);
    for (const link of await $("a[href]").evaluateAll(items => items.map(n => n.href))) {
      if (link.startsWith(origin + "/")) links.add(link);
      else assert.ok(link.startsWith("https://"));
    }
    for (const width of [1390, 880, 360, 420, 1280]) await size(width);
    await snapshot(path.slice(1) || "inicio");
    if (path === "/") {
      const leave = $("label[for=leave]");
      await leave.click();
      assert.ok(await $("#leave").isChecked());
      assert.ok(await $("#simulation .away").isVisible());
      assert.ok(!await $("#simulation .here").isVisible());
      await leave.click();
    }
    if (path === "/pacotes") {
      assert.equal(await $("main form").count(), actions.length);
      for (const action of actions) {
        const url = "/mostrar-" + action;
        const post = page.waitForResponse(r => r.url() === origin + url);
        await $(`form[action="${url}"] button`).click({noWaitAfter: true});
        assert.equal((await post).status(), 204);
      }
    }
  }
  for (const link of links) {
    const {pathname, hash} = new URL(link);
    if (hash) assert.ok(anchors.get(pathname)?.includes(hash.slice(1)), "Missing anchor " + link);
    if (!anchors.has(pathname)) assert.equal((await page.request.head(link)).status(), 200);
  }
  console.log("Páginas", routes.length, "links", links.size, "ações locais", submitted.length);
  const before = requests;
  await $("#demo").click();
  assert.equal(await $("#comparison tbody tr").count(), 3);
  assert.ok(await $("#timeline").isVisible());
  await $("#compare-tab").click();
  assert.ok(await $("#pair").isVisible());
  assert.equal(await $("#pair .runCard").count(), 2);
  assert.equal(await $("#pairTable tbody tr").count(), 18);
  assert.notEqual(await $("#runA").inputValue(), await $("#runB").inputValue());
  assert.match(await $("#pairTable").innerText(), /1080p60/);
  for (const id of ["#which","#runA","#runB"]) {
    const key = await $(id).inputValue();
    assert.ok((await $(id + " option:checked").innerText()).includes(key.slice(-6)));
  }
  const upload = $("#pairTable tbody tr").nth(4);
  const original = await upload.locator("td").allTextContents();
  assert.notEqual(original[0], original[1]);
  await $("#swapRuns").click();
  const swapped = await upload.locator("td").allTextContents();
  assert.deepEqual(swapped.slice(0,2), original.slice(0,2).reverse());
  assert.equal(Number(original[2].replace(",", ".")), -Number(swapped[2].replace(",", ".")));
  await $("#runA").selectOption(await $("#runB").inputValue());
  assert.notEqual(await $("#runA").inputValue(), await $("#runB").inputValue());
  await $("#pair").evaluate(el => el.scrollIntoView());
  await snapshot("comparar");
  for (const width of [1390, 930, 412, 360, 1280]) await size(width);
  await $("#timeline-tab").click();
  assert.equal(await $("#markers button").count(), 3);
  assert.equal(await $("#metric option").count(), 12);
  await $("#markers button").first().click();
  assert.equal(await $("#cursor").inputValue(), "26");
  assert.match(await $("#reading").textContent(), /Assistindo · 1080p60/);
  await $("body").press("Control+Home");
  await snapshot("painel");
  for (let i = 0; i < 12; i++) {
    await $("#metric").selectOption({index:i});
    assert.ok(await $("#legend").textContent());
    if (i === 8) {
      assert.match(await $("#legend").textContent(), /primeira imagem.*intervalo entre imagens/);
      assert.ok(await $("#plot .point.lilac").count());
    }
    if (i === 9) assert.match(await $("#legend").textContent(), /intervalo entre blocos/);
    if (i === 10) assert.match(await $("#legend").textContent(), /Direta para relay.*Relay para direta/);
    assert.ok(!/NaN|Infinity/.test(await $("#plot").innerHTML()));
  }
  assert.match(await $("#legend").textContent(), /Reordenados.*Reconstruídos.*Atrasados/);
  for (const width of [960, 740, 360, 412, 1330]) {
    await size(width);
    if (width === 412) await snapshot("compacto");
  }
  await $("#mode").selectOption("community");
  assert.equal(await $("#comparison tbody tr").count(), 1);
  assert.ok(!await $("#pair").isVisible());
  assert.ok(await $("#compare-tab").isDisabled());
  const csv = async (name, count) => {
    const pending = page.waitForEvent("download");
    await $("#csv").click();
    const download = await pending;
    assert.equal(download.suggestedFilename(), name);
    const text = await readFile(await download.path(), "utf8");
    const rows = text.trim().split("\r\n");
    assert.equal(rows.length, count + 1);
    assert.ok(rows.every(row => row.split(",").length === 24 && !/NaN|undefined/.test(row)));
    await download.delete();
  };
  await csv("exemplo-ficticio.csv", 1);
  const input = $("#files");
  await input.setInputFiles({name: "bad.json", mimeType: "application/json", buffer: Buffer.from("[")});
  await $("#status").getByText(/ler o JSON/).waitFor();
  assert.ok(await $("#demoNote").isVisible());
  await input.setInputFiles({name: "bad.csv", mimeType: "text/csv", buffer: Buffer.from("user,comment\n1,example")});
  await $("#status").getByText(/completo/).waitFor();
  assert.ok(await $("#demoNote").isVisible());
  if (json) {
    await input.setInputFiles(json);
    await $("#origin").getByText(/Arquivos locais/).waitFor();
    const n = await $("#which option").count();
    assert.ok(n > 0);
    assert.ok(!await $("#demoNote").isVisible());
    if (process.argv.includes("--trio")) {
      const trio = JSON.parse(await readFile(json, "utf8")).map(v => v.report);
      assert.equal(n, 3);
      await $("#compare-tab").click();
      const source = trio.find(v => v.samples.some(s => s.gauges.video?.role === "source"));
      const viewer = trio.find(v => v.samples.at(-1).totals.video_displayed > 0 &&
        v.samples.at(-1).totals.handovers === 1 && v.samples.length > 1);
      await $("#runA").selectOption(source.run);
      await $("#runB").selectOption(viewer.run);
      const frames = viewer.samples.filter(s => s.gauges.video?.role === "viewer");
      const dt = frames.at(-1).elapsed_ms - frames[0].elapsed_ms;
      const fps = (frames.at(-1).totals.video_displayed - frames[0].totals.video_displayed) * 1000 / dt;
      assert.ok(fps > 0 && fps < 90);
      const pair = $("#pairTable tbody tr").nth(8).locator("td");
      const rendered = new Intl.NumberFormat("pt-BR", {maximumFractionDigits: 2}).format(fps);
      assert.equal(await pair.nth(0).innerText(), "—");
      assert.equal(await pair.nth(1).innerText(), rendered);
      assert.equal(await pair.nth(2).innerText(), "—");
      for (const [offset,key] of ["first_frame_max_ms","decode_interval_max_ms","voice_interval_max_ms"].entries()) {
        const row = $("#pairTable tbody tr").nth(13 + offset).locator("td");
        for (const [side, run] of [source, viewer].entries()) {
          // Both participants may receive voice, including the video source.
          const times = run.samples.map(s => s[key]).filter(Number.isInteger);
          const shown = times.length ? new Intl.NumberFormat("pt-BR").format(Math.max(...times)) : "—";
          assert.equal(await row.nth(side).innerText(), shown);
        }
      }
      console.log("FPS de recepção no navegador e no arquivo", rendered);
    }
    await input.setInputFiles(json);
    await page.waitForFunction(() => document.querySelector("#files").files.length === 0);
    assert.equal(await $("#which option").count(), n);
    const csvPath = process.argv.find(s => s.startsWith("--csv="))?.slice(6);
    if (csvPath) {
      await input.setInputFiles(csvPath);
      await page.waitForFunction(() => document.querySelector("#files").files.length === 0);
      assert.equal(await $("#status").textContent(), "");
      assert.equal(await $("#which option").count(), n, "duplicate JSON and CSV samples");
    }
    const malformed = Buffer.from('[{"name":"<img src=/outside>"}]');
    await input.setInputFiles({name: "bad.json", mimeType: "application/json", buffer: malformed});
    await $("#status").getByText(/completo/).waitFor();
    assert.equal(await $("#which option").count(), n);
    await csv("manga-comparacao.csv", await $("#comparison tbody tr").count());
    console.log("Sessões locais importadas sem duplicação", n);
  }
  for (const lang of ["en", "es", "fr", "zh-Hans", "ja", "pt-BR"]) {
    await $("#report-lang").selectOption(lang);
    assert.equal(await $("html").getAttribute("lang"), lang);
    for (const width of [360, 930]) await size(width);
  }
  await $("#reset").click();
  assert.ok(!await $("#report").isVisible());
  assert.equal(await $("#comparison").innerHTML(), "");
  assert.equal(await $("#plot").innerHTML(), "");
  assert.equal(await $("#pairTable").innerHTML(), "");
  assert.equal(await $("#runA option").count(), 0);
  assert.deepEqual(await page.evaluate(() => [localStorage.length, sessionStorage.length, document.cookie]), [0,0,""]);
  assert.equal(requests, before, "Network access during analysis");
  assert.deepEqual(problems, []);
  assert.deepEqual(submitted, actions.map(action => ["POST", origin, origin + "/mostrar-" + action]));
  console.log("Edge · guia, links, métricas, gráficos e exportação verificados");
} finally {
  await browser.close();
}
