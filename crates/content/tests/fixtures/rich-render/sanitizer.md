## 锚点测试

<a id="custom-anchor" name="named">raw anchor</a>

<div id="div-id" class="x" style="color:red" onclick="alert(1)">raw div</div>

<script>alert(1)</script>

<iframe src="https://evil"></iframe>

<img src="x.png" onerror="alert(1)">

<a href="javascript:alert(1)">js link</a>

<a href="https://ok.example/">ok</a>

[local](#custom-anchor)

<form action="/x"><input name="q"></form>

<style>body{display:none}</style>

<details open><summary>s</summary>body</details>

<video controls src="/v.mp4"></video>

<svg><use href="#mi-info"></use></svg>

<math><mi>x</mi></math>
