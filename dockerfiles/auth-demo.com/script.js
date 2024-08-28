// script.js

const signout_url = "/auth/signout";
const refresh_url = "/auth/refresh";

// 处理401错误和未登录状态的函数
function handleUnauthorized() {
  const modal = document.getElementById("unAuthorizedModal");
  const confirmBtn = document.getElementById("unAuthorizedModalConfirm");
  const closeModal = document.getElementById("unAuthorizedModalClose");

  modal.style.display = "flex";

  let timeout = setTimeout(() => {
    window.location.href = "/signin/"; // 5秒后跳转到登录页面
  }, 5000);

  confirmBtn.onclick = (_e) => {
    clearTimeout(timeout);
    window.location.href = "/signin/";
  };

  closeModal.onclick = (_e) => {
    clearTimeout(timeout);
    modal.style.display = "none";
    window.location.href = "/signin/";
  };

  window.onclick = (event) => {
    if (event.target == modal) {
      clearTimeout(timeout);
      modal.style.display = "none";
      window.location.href = "/signin/";
    }
  };
}

// 处理注销逻辑
async function signOut() {
  try {
    await fetch(signout_url, {
      method: "POST",
      credentials: "include", // 确保cookie也被发送
    });
    localStorage.removeItem("accessToken"); // 清除access token
    window.location.href = "/"; // 跳转到首页
  } catch (error) {
    console.error("注销时出错:", error);
  }
}

function onCaptchaSuccess(buttonId) {
  document.getElementById(buttonId).disabled = false; // 启用按钮
}

function onCaptchaError(buttonId) {
  document.getElementById(buttonId).disabled = true; // 禁用按钮
}

// 登录逻辑
function onSubmitLogin(e) {
  e.preventDefault(); // 阻止表单提交

  const captchaResponse = turnstile.getResponse();
  if (captchaResponse.length === 0) {
    alert("请完成 Captcha 验证。");
    return;
  }

  const email = document.getElementById("username").value;
  const password = document.getElementById("password").value;

  const request = new XMLHttpRequest();
  request.open("POST", "/signin/email");
  request.setRequestHeader(
    "Authorization",
    "Basic " + btoa(email + ":" + password),
  );
  request.onload = function () {
    if (request.status === 200) {
      const accessToken = request.responseText;
      localStorage.setItem("accessToken", accessToken);
      window.location.href = "/console/";
    } else {
      if (request.responseText === "") {
        alert("登录失败，请检查您的凭据。");
      } else {
        alert("登录失败，请检查您的凭据：" + request.responseText);
      }
      window.location.reload();
    }
  };
  request.send(captchaResponse);
}

// For registration verification.
let register_email;
let register_password;

function onSubmitRegister(e) {
  e.preventDefault(); // 阻止表单提交

  const captchaResponse = turnstile.getResponse();
  if (captchaResponse.length === 0) {
    alert("请完成 Captcha 验证。");
    return;
  }

  register_email = document.getElementById("username").value;
  register_password = document.getElementById("password").value;

  const request = new XMLHttpRequest();
  request.open("POST", "/signup/email");
  request.setRequestHeader(
    "Authorization",
    "Basic " + btoa(register_email + ":" + register_password),
  );
  request.onload = function () {
    if (request.status === 200) {
      document.getElementById("verificationSection").style.display = "block";
      document.getElementById("registrationForm").style.display = "none";
    } else {
      if (request.responseText === "") {
        alert("注册失败，请重试。");
      } else {
        alert("注册失败，请重试：" + request.responseText);
      }
      window.location.reload();
    }
  };
  request.send(captchaResponse);
}

function verifyCode(e) {
  e.preventDefault(); // 阻止表单提交

  const code = document.getElementById("verificationCode").value;

  const request = new XMLHttpRequest();
  request.open("POST", `/signup/verify_email?code=${code}`);
  request.setRequestHeader(
    "Authorization",
    "Basic " + btoa(register_email + ":" + register_password),
  );
  request.onload = function () {
    if (request.status === 200) {
      const accessToken = request.responseText;
      localStorage.setItem("accessToken", accessToken);
      register_email = null;
      register_password = null;
      window.location.href = "/console/";
    } else {
      alert("验证码验证失败，请重试：" + request.status);
    }
  };
  request.send();
}

// 获取计数器值
async function fetchCounter() {
  try {
    const accessToken = localStorage.getItem("accessToken");
    const response = await fetch("/api/counter", {
      method: "GET",
      headers: {
        Authorization: "Bearer " + accessToken,
      },
    });

    if (response.ok) {
      const data = await response.text();
      document.getElementById("counterValue").innerText = data; // 更新显示数字
      return;
    } else if (response.status === 401) {
      const success = await refreshAccessToken();
      if (success) {
        await fetchCounter(); // 重试一次
      } else {
        return;
      }
    } else if (response.status === 429) {
      alert("操作过于频繁");
      return;
    } else {
      console.error("获取计数器时出错:", response.status);
    }
  } catch (error) {
    console.error("获取计数器时出错:", error);
  }
}

// 刷新 token
async function refreshAccessToken() {
  try {
    const response = await fetch(refresh_url, {
      method: "POST",
      credentials: "include", // 确保cookie也被发送
    });

    if (response.ok) {
      const accessToken = await response.text();
      localStorage.setItem("accessToken", accessToken); // 存储新的accessToken
      return true;
    } else if (response.status === 401 || response.status === 429) {
      handleUnauthorized(); // 提示未登录
      return false;
    } else {
      console.error("刷新Token时出错：", response.status);
      return false;
    }
  } catch (error) {
    console.error("刷新Token时出错：", error);
    return false;
  }
}

// 页面加载时要执行的功能
document.addEventListener("DOMContentLoaded", () => {
  if (window.location.pathname === "/console/") {
    fetchCounter(); // 获取计数器值
  }
});
