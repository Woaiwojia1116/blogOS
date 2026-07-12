---
title:       Arch Linux 配置手记
date:        2026-02-01
category:    Linux
summary:     记录 Arch Linux 安装、桌面环境与开发工具链的配置过程。
tags:        [Arch, Linux, config]
author:      ysd
---

# Arch Linux 配置手记

## 安装步骤

```bash
# 分区
fdisk /dev/sda
# 挂载
mount /dev/sda1 /mnt
# 安装 base
pacstrap /mnt base linux linux-firmware
# 生成 fstab
genfstab -U /mnt >> /mnt/etc/fstab
```

## 开发工具链

```bash
pacman -S base-devel rustup nodejs npm
rustup default stable
```
